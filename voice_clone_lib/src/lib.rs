pub mod error;

#[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
pub mod voice;

#[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
mod config;

#[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
mod audio;

#[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
mod model;

#[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
mod stft;

#[cfg(any(feature = "cpu", feature = "cuda", feature = "metal"))]
mod simple_vad;
