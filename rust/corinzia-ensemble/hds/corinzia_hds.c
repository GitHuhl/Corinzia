// corinzia_hds.c -- Corinzia's wrapper around HDS's effect bus (hds/src, copied verbatim from
// HDS; see hds/README.md). One instance = one HDS FX slot on a one-slot bus. Not from HDS:
// this file is Corinzia's own.
//
// Threads: czhds_new/czhds_free/czhds_set_rate allocate and free (main thread only);
// czhds_set_param/czhds_process never allocate (audio thread).
#include "fx/fx_chain.h"

#include <stdlib.h>
#include <string.h>

typedef struct {
    FXSlotParams params;
    FXSlotEngine engine;
    float slot_out_l, slot_out_r; // process_fx_chain's per-slot outputs (unused here)
} CzHds;

void *czhds_new(int type, float sample_rate) {
    CzHds *h = calloc(1, sizeof(CzHds));
    if (!h) return NULL;
    h->params.fx_type = (float)type;
    h->params.mix = 100.0f;
    h->params.fx_source = 0.0f;
    h->params.sidechain_source = -1.0f;
    h->params.input_from_slot = -1.0f;
    if (type == FX_TYPE_GATE) h->params.param[4] = 0.25f; // HDS's own seed for a new Gate (Hysteresis ~3 dB)
    reset_fx_engine(&h->engine, 1);
    fx_engine_set_sample_rate(&h->engine, 1, sample_rate);
    sync_fx_engine_types(&h->params, &h->engine, 1); // builds the state, here on the main thread
    return h;
}

void czhds_free(void *p) {
    CzHds *h = p;
    if (!h) return;
    fx_state_destroy(h->engine.active_type, h->engine.state);
    free(h);
}

// Rebuilds the state for a new rate (main thread): the effect starts from silence again.
void czhds_set_rate(void *p, float sample_rate) {
    CzHds *h = p;
    fx_engine_set_sample_rate(&h->engine, 1, sample_rate);
    sync_fx_engine_types(&h->params, &h->engine, 1);
}

void czhds_set_param(void *p, int index, float value) {
    CzHds *h = p;
    if (index >= 0 && index < FX_SLOT_PARAM_COUNT) h->params.param[index] = value;
}

void czhds_set_mix(void *p, float percent) { ((CzHds *)p)->params.mix = percent; }

// Processes n stereo frames. The inputs may be the outputs (in place).
void czhds_process(void *p, const float *in_l, const float *in_r, float *out_l, float *out_r, int n) {
    CzHds *h = p;
    float gr = 0.0f, dump = 0.0f;
    for (int i = 0; i < n; i++) {
        float l = in_l[i], r = in_r[i];
        float sc_l = l, sc_r = r;
        process_fx_chain(&h->params, &h->engine, 1, /* Parallel, as HDS's hosts run it */ 1, 0,
                         &sc_l, &sc_r, 1, &l, &r, &gr, &dump, &h->slot_out_l, &h->slot_out_r);
        out_l[i] = l;
        out_r[i] = r;
    }
}
