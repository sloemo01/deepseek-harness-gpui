//! SenseVoice speech recognition: model acquisition, the sherpa-onnx C API
//! binding, and the recognizer engine.
//!
//! `units::u077b` owns the configuration, wave validation, and preparation
//! contracts. `assets` fetches and verifies the pinned release files, `ffi`
//! loads the sherpa-onnx shared library at runtime, and `engine` runs the
//! Silero segmentation and SenseVoice decoding that the TypeScript recognizer
//! performs in its worker process.

pub mod assets;
pub mod engine;
pub mod ffi;
pub mod plugin;
pub mod units;
