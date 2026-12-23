//! GatorBass DSP: a physically modelled electric bass.
//!
//! - [`string`]: one physical string (dual-polarization digital waveguide, exciters, pickups).
//! - [`noise`]: playing noises (fret squeak, finger release, stop thud).
//! - [`params`]: the parameter table (stable ids and keys), formatting, parsing, saved state.
//! - [`instrument`]: strings, frets, MIDI, legato, vibrato, articulations, tone stage.
//! - [`ffi`]: the C interface the CLAP plugin and the standalone link against.
//!
//! The model runs at the host's sample rate; nothing on the audio path allocates.

// The literal constants (3.14159265, 6.2831853, 0.70710678) are kept as they were tuned: they
// are not exactly f32::consts::PI etc., and swapping them would change the sound (the golden
// fingerprints). Index loops mirror the model's equations over several parallel arrays.
#![allow(clippy::approx_constant, clippy::excessive_precision, clippy::needless_range_loop)]

pub mod ffi;
pub mod instrument;
pub mod noise;
pub mod params;
pub mod string;

pub use instrument::Instrument;
pub use params::{ParamInfo, Params, PARAMS};
pub use string::{GbString, StringParams};
