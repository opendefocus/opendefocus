//! Kernel stages: aperture group construction and packed integral tree building, used by WGPU dispatch.
/// Mean and deviation of aperture weights over groups of pixels.
pub mod adaptive_aperture_groups;
/// Packed integral trees for the exact Accurate gather.
pub mod adaptive_integral;
