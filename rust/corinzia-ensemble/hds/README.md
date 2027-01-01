# HDS's effects

`src/` is copied verbatim from HDS (https://github.com/GitHuhl/HDS), commit
`1bab37e7af664cfd2923b7eda2e6939be79e553e`: `src/core/hds_config.h` and, from
`src/fx`, `fx_chain.c/.h`, `fx_effects.h`, `fx_types.h` and the effect files.
Don't edit them here: change HDS, then copy the files again. `fx_nam.c` and
`fx_wav.c` are left out (NAM is set aside; `build.rs` builds with
`HDS_NAM_ENABLED=0`).

`corinzia_hds.c` is Corinzia's own wrapper (one effect slot), and
`src/hds_fx.rs` makes each effect a built-in CLAP effect. The broadcast
delay is compiled (it shares `fx_reverb_delay.c` with FDNVerb) but never
offered.

Licence: these copies are under the AGPL-3.0 as part of Corinzia only;
see `THIRD-PARTY-NOTICES.md` for the ports inside them.
