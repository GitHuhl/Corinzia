//! Corinzia's audio engine in Rust.
//!
//! * [`host`]: plugin hosting (CLAP bundles, VST3 bundles through [`vst3`],
//!   and the built-in Corinzia Ensemble);
//! * [`gui`]: plugin editor windows and the run loop their GUIs need;
//! * [`pool`]: plugin instances per track, on the main thread;
//! * [`media`]: sound files for audio tracks, decoded and resampled;
//! * [`snapshot`]: the immutable, sample-positioned render plan built from
//!   the project through the performance compiler;
//! * [`stretch`]: clips' sound stretched between their stretch markers;
//! * [`analysis`]: beats in recorded sound (a tempo map that follows it);
//! * [`loudness`]: integrated loudness and true peak of a render;
//! * [`bounce`]: audio export, rendered offline to a WAV file;
//! * [`engine`]: the realtime core and its UI handle (wait-free queues);
//! * [`workers`]: the threads instruments render on in parallel;
//! * [`backend`]: live output: PipeWire on Linux (feature `pipewire`),
//!   WASAPI on Windows (feature `wasapi`).

pub mod analysis;
pub mod bounce;
pub mod engine;
pub mod gui;
pub mod host;
pub mod loudness;
pub mod media;
pub mod pool;
pub mod scan;
pub mod room;
pub mod snapshot;
pub mod stretch;
pub mod vst3;
pub mod workers;
#[cfg(all(feature = "pipewire", target_os = "linux"))]
pub mod backend;
#[cfg(any(all(feature = "wasapi", windows), all(feature = "coreaudio", target_os = "macos")))]
#[path = "backend_cpal.rs"]
pub mod backend;
