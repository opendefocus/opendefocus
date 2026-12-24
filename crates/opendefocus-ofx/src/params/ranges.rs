//! Slider display ranges for parameters whose Nuke knobs had a narrower range than the hard limits.
//! Only the slider changes; the accepted range of each parameter is still defined in the parameter table.

/// Slider ranges (kOfxParamPropDisplayMin/Max) taken from the Nuke knobs
/// (`git show 4a36b73^:crates/opendefocus-nuke/src/consts.rs`, `with_range`). The hard range of
/// each row stays wider, so values outside the slider are still accepted. Parameters without a
/// Nuke range are not listed and keep their hard range as the slider.
pub const DISPLAY_RANGES: &[(&str, f64, f64)] = &[
    ("size", 0.0, 100.0),
    ("maxSize", 0.0, 100.0),
    ("cameraMaxSize", 0.0, 100.0),
    ("sizeMultiplier", 0.0, 2.0),
    ("highlightBoostAmount", 0.0, 50.0),
    ("highlightBoostThreshold", 0.0, 2.0),
    ("highlightBoostMaximum", 0.0, 100.0),
    ("bokehRingColor", 0.0, 1.0),
    ("bokehInnerColor", 0.001, 1.0),
    ("bokehBlades", 3.0, 16.0),
    ("bokehAngle", -180.0, 180.0),
    ("bokehAspectRatio", 0.0, 2.0),
    ("catseyeAmount", -1.0, 1.0),
    ("catseyeGamma", 0.2, 4.0),
    ("catseyeSoftness", 0.01, 1.0),
    ("catseyeStart", 0.0, 1.0),
    ("catseyeEnd", 0.0, 1.0),
    ("irisWideOpen", 0.7, 8.0),
    ("irisRotation", -30.0, 30.0),
    ("barndoorsGamma", 0.2, 4.0),
    ("astigmatismGamma", 0.2, 4.0),
    ("axialAberrationAmount", -1.0, 1.0),
    ("sphericalAberrationAmount", -1.0, 1.0),
    ("comaAmount", -1.0, 1.0),
    ("shimmerScale", 0.1, 2.0),
    ("shimmerAngle", -90.0, 90.0),
    ("lensDirtSize", 0.05, 2.0),
    ("lensDirtShift", -2.0, 2.0),
    ("fieldCurvatureAmount", -50.0, 50.0),
    ("focusTiltAmount", -100.0, 100.0),
    ("focusTiltAngle", -180.0, 180.0),
    ("waterDropsSize", 0.0, 0.05),
    ("waterDropsSpeed", 0.0, 5.0),
    ("waterDropsAngle", -90.0, 90.0),
    ("waterDropsDistance", 0.001, 10.0),
    ("waterDropsBlur", 0.0, 100.0),
    ("waterDropsBrightness", 0.0, 50.0),
    ("wetLensThreshold", 0.0, 50.0),
    ("wetLensFlares", 0.0, 2.0),
    ("wetLensFlareSize", 0.0, 1.0),
    ("wetLensPlanes", 0.0, 2.0),
    ("wetLensPlaneSize", 0.0, 0.6),
    ("wetLensDropSize", 0.0, 0.1),
    ("wetLensSpeed", 0.0, 5.0),
    ("lateralChromaticAberrationGamma", 0.2, 4.0),
    ("diffusionSize", 0.0, 0.2),
    ("bloomSize", 0.0, 0.2),
    ("bloomThreshold", 0.0, 10.0),
    ("vignettingFalloff", 0.5, 6.0),
];

/// The display range listed for a parameter, if the Nuke plugin had one.
pub(super) fn display_range(name: &str) -> Option<(f64, f64)> {
    DISPLAY_RANGES
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|&(_, min, max)| (min, max))
}
