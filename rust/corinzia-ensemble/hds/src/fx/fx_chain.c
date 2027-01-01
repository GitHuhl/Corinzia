// fx_chain.c -- the FX slot bus: the per-slot state lifecycle, the Series/Parallel routing
// dispatcher (process_fx_chain), and the shared WAV loader. Each FX_TYPE_* effect's own DSP lives in
// src/fx/ (one file per family, see src/fx/fx_effects.h). Linked into synth_engine, hds.clap and
// hds_fx.clap; see fx_chain.h for the public interface. Slot and source counts are runtime
// parameters, so the synth's 12-slot bus and HDS FX's 32-slot bus share the same objects.
//
// FXSlotParams/FXSlotEngine and every FX_TYPE_* value live in fx_types.h.

#include "fx/fx_chain.h"
#include "fx/fx_effects.h" // per-effect run_fx_*() and meter readback (src/fx/*.c)

#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef HDS_NAM_ENABLED
#define HDS_NAM_ENABLED 1
#endif
#if HDS_NAM_ENABLED
#include "fx/nam_bridge.h"
#endif

// --- HDS's own hosts' MIDI globals (moved here from fx_pitch.c). The effects no longer read them:
// each host copies them into every slot with fx_engine_midi_from_globals() before running the bus.
// -1 = no note currently held (MIDI Target Source mode then falls back to no correction, same as an
// unvoiced input); else the current monophonic MIDI note number. Set by handle_note_on/
// handle_note_off (via g_hardtune_note_stack, declared later where MonoNoteStack is defined --
// these two plain floats live here instead, before run_fx_hardtune's own definition, since that
// function needs them and is defined well before MonoNoteStack is).
float g_hardtune_held_note = -1.0f;
// Live pitch bend, in SEMITONES (already scaled by Program 0's own pb_range_up/pb_range_down, the
// same convention render_audio_block's own per-Program pitch bend already uses -- see
// dispatch_midi_event's own HDS_MIDI_PITCH_BEND branch). Applied by FX_TYPE_HARDTUNE as a final
// multiplicative adjustment layered on top of its ALREADY-corrected pitch, unconditionally
// (regardless of Target Source) -- see that effect's own comment for why it's never fed back into
// detection or quantization.
float g_hardtune_bend_semitones = 0.0f;
// Mod Wheel (CC1) and channel aftertouch, mirrored from MidiLiveState purely so FX_TYPE_HARDTUNE's
// own Vibrato Depth can be scaled by a live controller (same "gate an LFO depth with the mod
// wheel" idea as PackLfoParams.mod_source_cc, but this global effect has no MidiLiveState of its
// own to read -- same reason g_hardtune_bend_semitones/g_hardtune_held_note are globals instead).
// Updated by dispatch_midi_event's HDS_MIDI_CC/HDS_MIDI_CHANNEL_PRESSURE branches, right alongside
// their canonical MidiLiveState update.
float g_hardtune_modwheel = 0.0f;
float g_hardtune_channel_pressure = 0.0f;

static const FxMidiInputs fx_midi_idle = { -1.0f, 0.0f, 0.0f, 0.0f };

void reset_fx_engine(FXSlotEngine *engine, int slot_count) {
    for (int s = 0; s < slot_count; s++) {
        engine[s].active_type = FX_TYPE_OFF; engine[s].state = NULL; engine[s].midi = fx_midi_idle;
        engine[s].sample_rate = (float)SAMPLE_RATE;
    }
}

void fx_engine_set_sample_rate(FXSlotEngine *engine, int slot_count, float sample_rate) {
    if (sample_rate < 8000.0f) sample_rate = 8000.0f;
    if (sample_rate > (float)FX_MAX_SAMPLE_RATE) sample_rate = (float)FX_MAX_SAMPLE_RATE;
    for (int s = 0; s < slot_count; s++) {
        if (engine[s].sample_rate == sample_rate) continue;
        fx_state_destroy(engine[s].active_type, engine[s].state);
        engine[s].state = NULL;
        engine[s].active_type = FX_TYPE_OFF; // the next sync_fx_engine_types() rebuilds it at the new rate
        engine[s].sample_rate = sample_rate;
    }
}

void fx_engine_set_midi(FXSlotEngine *engine, int slot_count, const FxMidiInputs *midi) {
    for (int s = 0; s < slot_count; s++) engine[s].midi = *midi;
}

void fx_engine_midi_from_globals(FXSlotEngine *engine, int slot_count) {
    const FxMidiInputs m = { g_hardtune_held_note, g_hardtune_bend_semitones,
                             g_hardtune_modwheel, g_hardtune_channel_pressure };
    fx_engine_set_midi(engine, slot_count, &m);
}

// Runs the FX_SLOT_COUNT-slot FX bus in place on one stereo sample. Called once per sample
// (not per voice) on the fully summed mix -- see render_audio_block, where this sits after all
// voices (and the external input) have been added together, and before master_volume is
// applied. Ported effects land as new cases in the inner switch; each one reads/writes its own
// fx_engine[s].state (created by fx_state_create() at the type change in sync_fx_engine_types()) and is
// responsible for freeing it if it allocated anything, via a matching branch in the "type
// changed" block below. Until effects are ported in, every fx_type other than Off is unreached
// and simply passes the dry signal through unchanged, same as Off.
//
// routing_mode selects how source_id's OWN assigned slots combine. Both of this file's callers
// (backend.c's render_audio_block, hds_fx_plugin.c's process()) always pass 1 (Parallel) --
// neither exposes a way to pick Series anymore (chain_to_next fully expresses what Series used to
// mean, see its own comment on FXSlotParams in fx_types.h), so mode 0 below is effectively dead
// code, kept only because this function's signature still accepts it: 0 = Series, each of this
// source's slots fed the previous one's output (in physical slot-array order -- a slot not
// assigned to this source is simply skipped,
// so Series order among a source's own slots is still exactly array order), *l/*r updated in
// place after every owned slot. FXSlotParams.chain_to_next is entirely IGNORED in this mode --
// every slot is already chained unconditionally, so there's nothing left for it to express.
//
// 1 = Parallel, GROUPED: each owned slot starts a fresh "branch" fed by the SAME original dry
// input, UNLESS the previous owned slot had chain_to_next set, in which case this slot instead
// continues that branch -- fed by the previous slot's own output, not the shared dry input --
// exactly like Series would, just scoped to this one branch. A branch closes (and its final
// result is added into the running sum) the moment a slot doesn't continue it: either the next
// owned slot didn't ask to (chain_to_next left off, the default), or there is no next owned slot.
// The sum is then divided by the number of BRANCHES that closed, not the number of raw slots that
// participated -- chaining N slots together still counts as exactly one branch in the average, the
// same weight a single unchained slot would carry, matching how a parallel mixer bus should treat
// "one processed signal" whether it took one plugin or three to get there. An Off/bypassed slot
// still passes its own dry input through as its output unchanged (same "contributes its own
// unprocessed dry copy" rule this mode has always had -- unlike the flat filter chain's own
// Parallel mode, see render_audio_block's filter dispatch, where an Off slot is excluded from the
// sum entirely) and the branch it's part of continues exactly as if it had done real work.
// With no slot anywhere setting chain_to_next (every FXSlotParams' own default), every owned slot
// opens and immediately closes its own one-slot branch -- reproducing today's original Parallel
// behavior byte-for-byte, just computed through the more general branch bookkeeping.
//
// Both modes: a source using only 1 or 2 slots in Parallel isn't attenuated as if all 12 had
// participated (the divisor is real branch count, not FX_SLOT_COUNT). A source that owns zero
// slots (Series or Parallel alike) is a correct no-op: *l/*r pass through unchanged.
//
// Called once per source per sample (not per voice) -- see render_audio_block, which loops this
// over every source (Program + each ext-in pair) on that source's own dry bus, after all voices
// have been summed (for the Program bus) and before that source's contribution is added into
// whichever output pair(s) it's routed to. fx_engine[] stays indexed by physical slot id
// regardless of which source owns a slot this block, so a slot's lazily-allocated DSP state
// (e.g. a delay's buffered tail) survives a live source reassignment exactly like it already
// survives a live bypass toggle.
// Type-change bookkeeping (free a slot's old effect state when its Type changed) -- a per-
// PHYSICAL-SLOT task, completely independent of which source is dispatching. Used to run inside
// process_fx_chain() itself, once per call; now a separate, explicitly-named step the CALLER runs
// once per block (see render_audio_block, right before its per-sample loop), since a slot's Type
// can only ever change in response to an OSC message drained between blocks, never mid-block --
// with SOURCE_COUNT sources each independently calling process_fx_chain() every single sample,
// redoing this scan from inside that function meant redoing it SOURCE_COUNT times per sample for
// no reason (a real, measured underrun regression at any voice count, since it's a flat per-
// sample tax paid regardless of patch complexity). PRECONDITION for process_fx_chain() below:
// this must be called at least once after any fx_type change and before that slot is dispatched --
// render_audio_block satisfies this once per block; a test or other direct caller driving
// process_fx_chain() outside render_audio_block must call this itself first.
void *fx_state_create(int type, const FXSlotParams *params, float sample_rate) {
    switch (type) {
        case FX_TYPE_ENSEMBLE: return fx_ensemble_create(params, sample_rate);
        case FX_TYPE_STEREOCHORUS: return fx_stereochorus_create(params, sample_rate);
        case FX_TYPE_STEREODOUBLER: return fx_stereodoubler_create(params, sample_rate);
        case FX_TYPE_TAPEDELAY2: return fx_tapedelay2_create(params, sample_rate);
        case FX_TYPE_CREAMCOAT: return fx_creamcoat_create(params, sample_rate);
        case FX_TYPE_DENSITY3: return fx_density3_create(params, sample_rate);
        case FX_TYPE_POINTYGUITAR: return fx_pointyguitar_create(params, sample_rate);
        case FX_TYPE_GUITARCONDITIONER: return fx_guitarconditioner_create(params, sample_rate);
        case FX_TYPE_CABS2: return fx_cabs2_create(params, sample_rate);
        case FX_TYPE_FETCOMP: return fx_fetcomp_create(params, sample_rate);
        case FX_TYPE_DBX160: return fx_dbx160_create(params, sample_rate);
        case FX_TYPE_FAIRKID67: return fx_fairkid67_create(params, sample_rate);
        case FX_TYPE_OPTOCOMP: return fx_optocomp_create(params, sample_rate);
        case FX_TYPE_EQ3: return fx_eq3_create(params, sample_rate);
        case FX_TYPE_SSL4K: return fx_ssl4k_create(params, sample_rate);
        case FX_TYPE_MULTIFILTER: return fx_multifilter_create(params, sample_rate);
        case FX_TYPE_DEESSER: return fx_deesser_create(params, sample_rate);
        case FX_TYPE_GATE: return fx_gate_create(params, sample_rate);
        case FX_TYPE_LIMITER: return fx_limiter_create(params, sample_rate);
        case FX_TYPE_PEAKMAX: return fx_peakmax_create(params, sample_rate);
        case FX_TYPE_HARDTUNE: return fx_hardtune_create(params, sample_rate);
        case FX_TYPE_DBX120X: return fx_dbx120x_create(params, sample_rate);
        case FX_TYPE_FDNVERB: return fx_fdnverb_create(params, sample_rate);
        case FX_TYPE_BROADCAST_DELAY: return fx_broadcastdelay_create(params, sample_rate);
#if HDS_NAM_ENABLED
        case FX_TYPE_NAM: return fx_nam_create(params);
#endif
        default: return NULL;
    }
}

void fx_state_destroy(int type, void *state) {
    if (!state) return;
    // FX_TYPE_NAM's state owns real C++ objects (via the bridge) that a bare free() would
    // leak rather than destroy -- see fx_nam_free_state()'s own comment. Every other
    // effect's state is plain data, safe for the generic free() below.
#if HDS_NAM_ENABLED
    if (type == FX_TYPE_NAM) fx_nam_free(state);
#else
    (void)type;
#endif
    free(state);
}

void sync_fx_engine_types(const FXSlotParams *fx_params, FXSlotEngine *fx_engine, int slot_count) {
    for (int s = 0; s < slot_count; s++) {
        int type = (int)fx_params[s].fx_type;
        if (type != fx_engine[s].active_type) {
            fx_state_destroy(fx_engine[s].active_type, fx_engine[s].state);
            fx_engine[s].state = fx_state_create(type, &fx_params[s], fx_engine[s].sample_rate);
            fx_engine[s].active_type = type;
        }
    }
}

// sc_snapshot_l/r: every source's own pre-FX dry signal THIS SAME SAMPLE, frozen before any
// source's own FX chain (including this call) has mutated its bus_l/bus_r in place -- see
// FXSlotParams.sidechain_source's own comment for why a live/mutating read would give a slot an
// order-dependent (sometimes pre-FX, sometimes post-FX) view of another source depending purely on
// which SOURCE_COUNT index happens to be processed first. Read-only here; only FX_TYPE_FAIRKID67
// currently uses it, via an explicit index lookup right after dry_l/dry_r below -- every other
// effect ignores it completely, same posture as any other per-slot field it doesn't read.
// gr_db_out[FX_SLOT_COUNT] (required, not NULL-able -- same convention as render_audio_block's own
// ext_in_peak_out): this call writes gr_db_out[s] for every slot s it owns (fx_params[s].fx_source
// == source_id), 0.0f for a bypassed/off/non-GR-capable slot, or that slot's own effect state's
// last_gr_db otherwise. A slot NOT owned by this source_id is left untouched by this call -- since
// render_audio_block calls this once per source and slots partition cleanly by fx_source, every
// slot ends up written by exactly the one call that owns it (see render_audio_block's own zeroing
// of the whole array before its source loop, which covers a source with zero owned slots).
// slot_out_l/r[FX_SLOT_COUNT] (required, not NULL-able, PERSISTENT across calls -- owned by the
// caller's own long-lived engine state, e.g. HdsEngineState/HdsFxPlugin, never a stack array):
// every slot s this call actually processes (owned or not -- see the Off/bypassed early-skip path
// below) gets its own just-computed post-mix output written here unconditionally, in POOL-SLOT
// order rather than per-source. This is what FXSlotParams.input_from_slot reads from (see that
// field's own comment) to let one slot's Input be explicitly another slot's real output, anywhere
// in the shared pool, independent of fx_source/chain_to_next's own same-source array-position
// adjacency. A slot whose OWN source hasn't run yet this sample simply still holds last sample's
// value here -- the same frozen-snapshot tradeoff sc_snapshot_l/r above already accepts.
void process_fx_chain(const FXSlotParams *fx_params, FXSlotEngine *fx_engine, int slot_count, int routing_mode, int source_id, const float *sc_snapshot_l, const float *sc_snapshot_r, int source_count, float *l, float *r, float *gr_db_out, float *dump_avail_out, float *slot_out_l, float *slot_out_r) {
    // A NaN/Inf sample reaching a slot is never a valid audio value, but several ported effects'
    // own persistent state (e.g. run_fx_tapedelay2's sweepL/R, accumulated from squared input) has
    // no boundary check of its own -- once poisoned, a non-finite value can propagate into a
    // floorf()-derived array index, which is undefined behavior in C and a real crash/heap-
    // corruption vector, not just a silent glitch. Sanitized once here, at the one chokepoint every
    // slot's input already flows through, rather than in each of the ~20 ported effects individually.
    if (!isfinite(*l)) *l = 0.0f;
    if (!isfinite(*r)) *r = 0.0f;
    float parallel_in_l = *l, parallel_in_r = *r;
    float parallel_sum_l = 0.0f, parallel_sum_r = 0.0f;
    int parallel_branch_count = 0;

    // Parallel-only branch state (unused, and harmless, in Series mode): branch_l/r is the
    // running output of whichever branch is currently open; branch_open is false until the first
    // owned slot of a new branch runs; continue_branch is true when the PREVIOUS owned slot's own
    // chain_to_next asked THIS slot to continue its branch rather than start a fresh one.
    float branch_l = parallel_in_l, branch_r = parallel_in_r;
    bool branch_open = false;
    bool continue_branch = false;

    for (int s = 0; s < slot_count; s++) {
        if ((int)fx_params[s].fx_source != source_id) continue; // not this source's slot
        int type = fx_engine[s].active_type;

        // Explicit cross-slot Input override (FXSlotParams.input_from_slot) always wins over
        // fx_source/chain_to_next when set -- see that field's own comment. Never trust a
        // self-reference even though the GUI already refuses to let one be picked: wire/state data
        // (a loaded project, a live OSC write) is never assumed sane just because the UI is.
        int input_from = (fx_params[s].input_from_slot >= 0.0f) ? (int)(fx_params[s].input_from_slot + 0.5f) : -1;
        if (input_from == s || input_from < 0 || input_from >= slot_count) input_from = -1;

        float dry_l, dry_r;
        if (input_from >= 0) {
            // Starts a fresh one-slot branch fed by another slot's own last-computed output,
            // completely independent of continue_branch -- this slot can never ALSO be a genuine
            // chain_to_next continuation target for real (the GUI only lets input_from_slot be set
            // on a chain head), so there's nothing to preserve by honoring continue_branch here.
            if (branch_open) { parallel_sum_l += branch_l; parallel_sum_r += branch_r; parallel_branch_count++; }
            dry_l = slot_out_l[input_from]; dry_r = slot_out_r[input_from];
            branch_open = true;
        } else if (routing_mode == 0) {
            dry_l = *l; dry_r = *r; // Series -- chain_to_next ignored, always the running chain result
        } else if (continue_branch) {
            dry_l = branch_l; dry_r = branch_r; // Parallel, continuing an already-open branch
        } else if (fx_params[s].bypass != 0.0f || type == FX_TYPE_OFF) {
            // Parallel, NOT continuing a branch, and this slot does nothing (Off or bypassed): a
            // pure dry-passthrough slot like this would otherwise open its own one-slot branch,
            // averaged in at full weight against every real effect sharing this source -- diluting
            // them proportionally to how many unused/Off slots merely happen to share this source,
            // never a musically intended result. This is exactly what a shared FX-slot pool makes
            // likely (e.g. HDS FX's own pool defaults every never-configured slot to the same
            // source) -- confirmed directly: a single real effect sharing a source with 31 default
            // Off slots was audible at roughly 1/32 its real level before this fix. Skip it
            // entirely instead: no branch opens, gr_db_out already defaults to 0.0f for it below,
            // and the NEXT owned slot starts fresh rather than "continuing" a branch that never
            // really existed. A source with ONLY Off/bypassed slots therefore still ends with
            // parallel_branch_count == 0 -- the exact same, already-correct "no owned slots"
            // passthrough this function's own finalization below already handles.
            gr_db_out[s] = 0.0f;
            dump_avail_out[s] = 0.0f;
            continue_branch = false;
            slot_out_l[s] = parallel_in_l; slot_out_r[s] = parallel_in_r; // still publish something sane for any OTHER slot's input_from_slot pointed at this one
            continue;
        } else {
            if (branch_open) { parallel_sum_l += branch_l; parallel_sum_r += branch_r; parallel_branch_count++; }
            dry_l = parallel_in_l; dry_r = parallel_in_r; // Parallel, starting a fresh branch
            branch_open = true;
        }

        // Sidechain key lookup (see this function's own sc_snapshot_l/r comment above and
        // FXSlotParams.sidechain_source's own comment): "Same as Source" (the default, and any
        // out-of-range value) self-keys off this slot's own dry input, exactly reproducing
        // ordinary non-external-sidechain compression.
        float sc_l, sc_r;
        int sc_src = (int)fx_params[s].sidechain_source;
        if (sc_src < 0 || sc_src >= source_count) {
            sc_l = dry_l; sc_r = dry_r;
        } else {
            sc_l = sc_snapshot_l[sc_src]; sc_r = sc_snapshot_r[sc_src];
        }

        float out_l, out_r;
        gr_db_out[s] = 0.0f; // default: bypassed/off/non-GR-capable -- overwritten below for the 4 GR-capable types
        dump_avail_out[s] = 0.0f; // default: not a broadcast-delay slot -- overwritten below for FX_TYPE_BROADCAST_DELAY
        if (fx_params[s].bypass != 0.0f || type == FX_TYPE_OFF) {
            out_l = dry_l; out_r = dry_r; // pass-through, dry
        } else {
            float wet_l = dry_l, wet_r = dry_r;
            switch (type) {
                case FX_TYPE_ENSEMBLE: run_fx_ensemble(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_CREAMCOAT: run_fx_creamcoat(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_DENSITY3: run_fx_density3(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_STEREOCHORUS: run_fx_stereochorus(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_STEREODOUBLER: run_fx_stereodoubler(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_TAPEDELAY2: run_fx_tapedelay2(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_POINTYGUITAR: run_fx_pointyguitar(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_GUITARCONDITIONER: run_fx_guitarconditioner(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_CABS2: run_fx_cabs2(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
#if HDS_NAM_ENABLED
                case FX_TYPE_NAM: run_fx_nam(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
#endif
                case FX_TYPE_GATE:
                    run_fx_gate(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_gate_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_EQ3: run_fx_eq3(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_LIMITER:
                    run_fx_limiter(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_limiter_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_FETCOMP:
                    run_fx_fetcomp(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_fetcomp_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_FAIRKID67:
                    run_fx_fairkid67(&fx_engine[s], &fx_params[s], &wet_l, &wet_r, sc_l, sc_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_fairkid67_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_PEAKMAX:
                    run_fx_peakmax(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_peakmax_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_MULTIFILTER: run_fx_multifilter(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_OPTOCOMP:
                    run_fx_optocomp(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_optocomp_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_DEESSER:
                    run_fx_deesser(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_deesser_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_HARDTUNE: run_fx_hardtune(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_FDNVERB: run_fx_fdnverb(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_SSL4K: run_fx_ssl4k(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_DBX160:
                    run_fx_dbx160(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) gr_db_out[s] = fx_dbx160_gr_db(fx_engine[s].state);
                    break;
                case FX_TYPE_BROADCAST_DELAY:
                    run_fx_broadcastdelay(&fx_engine[s], &fx_params[s], &wet_l, &wet_r);
                    if (fx_engine[s].state) dump_avail_out[s] = fx_broadcastdelay_dump_avail_sec(fx_engine[s].state);
                    break;
                case FX_TYPE_DBX120X: run_fx_dbx120x(&fx_engine[s], &fx_params[s], &wet_l, &wet_r); break;
                case FX_TYPE_OFF:
                default:
                    break; // pass-through
            }
            float mix = fmaxf(0.0f, fminf(100.0f, fx_params[s].mix)) / 100.0f;
            out_l = dry_l * (1.0f - mix) + wet_l * mix;
            out_r = dry_r * (1.0f - mix) + wet_r * mix;
        }

        slot_out_l[s] = out_l; slot_out_r[s] = out_r; // see this function's own slot_out_l/r comment -- published unconditionally, regardless of routing_mode

        if (routing_mode == 0) {
            *l = out_l;
            *r = out_r;
        } else {
            branch_l = out_l; branch_r = out_r;
            continue_branch = (fx_params[s].chain_to_next != 0.0f);
        }
    }

    if (routing_mode == 1) {
        if (branch_open) { parallel_sum_l += branch_l; parallel_sum_r += branch_r; parallel_branch_count++; } // close the final still-open branch
        if (parallel_branch_count > 0) {
            *l = parallel_sum_l / (float)parallel_branch_count;
            *r = parallel_sum_r / (float)parallel_branch_count;
        }
        // parallel_branch_count == 0: *l/*r already untouched (still the original dry input),
        // which is the correct "this source owns no slots" passthrough.
    }
}
