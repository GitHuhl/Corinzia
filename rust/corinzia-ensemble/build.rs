// Builds HDS's effects (hds/src, C, copied verbatim from HDS) and Corinzia's wrapper around them.
fn main() {
    let files = ["fx_chain", "fx_airwindows_mod", "fx_airwindows_tone", "fx_compressors", "fx_eq_filter", "fx_limiters", "fx_pitch", "fx_reverb_delay"];
    let mut b = cc::Build::new();
    b.std("gnu11").include("hds/src").define("HDS_NAM_ENABLED", "0").opt_level(2).warnings(false).file("hds/corinzia_hds.c");
    for f in files {
        b.file(format!("hds/src/fx/{f}.c"));
    }
    b.compile("corinzia_hds");
    println!("cargo:rerun-if-changed=hds");
    println!("cargo:rustc-link-lib=m");
}
