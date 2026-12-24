//! Enable-state sync: greys out the parameters that a toggle or filter choice does not apply to,
//! through the host's enabled property.

use super::{
    HostSuites, OFX_PARAM_PROP_ENABLED, OfxParamHandle, OfxParamSetHandle, OfxPropertySetHandle,
    PARAMS, Props, Result, c_int, c_string, check, param_get_bool, param_get_i32, stored_suites,
};

/// Enable toggles and the sub-parameters each one gates. Hosts grey out a gated parameter
/// while its toggle is off.
pub(super) const GATED_BY_TOGGLE: &[(&str, &[&str])] = &[
    (
        "highlightBoostEnable",
        &[
            "highlightBoostAmount",
            "highlightBoostThreshold",
            "highlightBoostMaximum",
            "highlightBoostAdapt",
        ],
    ),
    (
        "catseyeEnable",
        &[
            "catseyeAmount",
            "catseyeGamma",
            "catseyeSoftness",
            "catseyeInverse",
            "catseyeStart",
            "catseyeEnd",
        ],
    ),
    (
        "axialAberrationEnable",
        &["axialAberrationAmount", "axialAberrationColorType"],
    ),
    ("irisEnable", &["irisWideOpen", "irisRotation"]),
    ("sphericalAberrationEnable", &["sphericalAberrationAmount"]),
    ("comaEnable", &["comaAmount"]),
    (
        "shimmerEnable",
        &[
            "shimmerAmount",
            "shimmerColor",
            "shimmerRainbow",
            "shimmerSoftness",
            "shimmerScale",
            "shimmerAngle",
            "shimmerSeed",
        ],
    ),
    (
        "lensDirtEnable",
        &["lensDirtAmount", "lensDirtSize", "lensDirtShift"],
    ),
    ("fieldCurvatureEnable", &["fieldCurvatureAmount"]),
    ("focusTiltEnable", &["focusTiltAmount", "focusTiltAngle"]),
    (
        "astigmatismEnable",
        &["astigmatismAmount", "astigmatismGamma"],
    ),
    (
        "waterDropsEnable",
        &[
            "waterDropsAmount",
            "waterDropsSize",
            "waterDropsFineDrops",
            "waterDropsIrregularity",
            "waterDropsRunning",
            "waterDropsSpeed",
            "waterDropsAngle",
            "waterDropsRefraction",
            "waterDropsDispersion",
            "waterDropsEdges",
            "waterDropsAutoBlur",
            "waterDropsBrightness",
            "waterDropsSeed",
            "waterDropsMap",
        ],
    ),
    (
        "wetLensEnable",
        &[
            "wetLensThreshold",
            "wetLensAmount",
            "wetLensFlares",
            "wetLensFlareSize",
            "wetLensVariation",
            "wetLensDetail",
            "wetLensPlanes",
            "wetLensPlaneCount",
            "wetLensPlaneSize",
            "wetLensStreaks",
            "wetLensDrops",
            "wetLensDropSize",
            "wetLensSpeed",
            "wetLensSeed",
        ],
    ),
    (
        "lateralChromaticAberrationEnable",
        &[
            "lateralChromaticAberrationAmount",
            "lateralChromaticAberrationGamma",
        ],
    ),
    ("diffusionEnable", &["diffusionAmount", "diffusionSize"]),
    (
        "bloomEnable",
        &["bloomAmount", "bloomSize", "bloomThreshold"],
    ),
    (
        "vignettingEnable",
        &["vignettingAmount", "vignettingStart", "vignettingFalloff"],
    ),
    (
        "barndoorsEnable",
        &[
            "barndoorsAmount",
            "barndoorsGamma",
            "barndoorsInverse",
            "barndoorsTop",
            "barndoorsBottom",
            "barndoorsLeft",
            "barndoorsRight",
        ],
    ),
];

/// Sets kOfxParamPropEnabled on each gated parameter from the current values of its toggle.
/// The bokeh knobs follow the filter type choice (see the loop at the end).
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host rejects a call.
///
/// # Safety
///
/// `param_set` must be the parameter set of the effect instance, valid for the call.
pub unsafe fn sync_enabled(param_set: OfxParamSetHandle) -> Result<()> {
    let suites = stored_suites()?;
    for (toggle, dependents) in GATED_BY_TOGGLE {
        // SAFETY: `param_set` is valid per this function's contract.
        let param = unsafe { param_handle(&suites, param_set, toggle) }?;
        let on = param_get_bool(param, 0.0)?;
        for name in *dependents {
            // SAFETY: as above.
            unsafe { set_enabled(&suites, param_set, name, on) }?;
        }
    }
    // The free colours apply to the Custom pair (choice index 3) only.
    // SAFETY: as above.
    let (aberration, colors) = unsafe {
        (
            param_handle(&suites, param_set, "axialAberrationEnable")?,
            param_handle(&suites, param_set, "axialAberrationColorType")?,
        )
    };
    let custom = param_get_bool(aberration, 0.0)? && param_get_i32(colors, 0.0)? == 3;
    for name in ["axialAberrationFrontColor", "axialAberrationBackColor"] {
        // SAFETY: as above.
        unsafe { set_enabled(&suites, param_set, name, custom) }?;
    }
    // The blur of the drops is either automatic, from a distance, or set by hand.
    // SAFETY: as above.
    let (drops, automatic) = unsafe {
        (
            param_handle(&suites, param_set, "waterDropsEnable")?,
            param_handle(&suites, param_set, "waterDropsAutoBlur")?,
        )
    };
    let (drops, automatic) = (param_get_bool(drops, 0.0)?, param_get_bool(automatic, 0.0)?);
    for (name, on) in [
        ("waterDropsDistance", drops && automatic),
        ("waterDropsBlur", drops && !automatic),
    ] {
        // SAFETY: as above.
        unsafe { set_enabled(&suites, param_set, name, on) }?;
    }
    // The side applies to the bokeh grid (choice index 2) only.
    // SAFETY: as above.
    let view = unsafe { param_handle(&suites, param_set, "view") }?;
    let shows_grid = param_get_i32(view, 0.0)? == 2;
    // SAFETY: as above.
    unsafe { set_enabled(&suites, param_set, "viewSide", shows_grid) }?;
    // The bokeh shape knobs apply to the Disc and Blade filters (choice index 1 and 2), and
    // the blade count only to Blade (index 2). The Simple filter (index 0) and the Image filter
    // (index 3) ignore them all.
    // SAFETY: as above.
    let filter = unsafe { param_handle(&suites, param_set, "bokehFilterType") }?;
    let filter_index = param_get_i32(filter, 0.0)?;
    for def in PARAMS {
        if def.group != "bokeh" || def.name == "bokehFilterType" {
            continue;
        }
        let on = if def.name == "bokehBlades" {
            filter_index == 2
        } else {
            matches!(filter_index, 1 | 2)
        };
        // SAFETY: as above.
        unsafe { set_enabled(&suites, param_set, def.name, on) }?;
    }
    Ok(())
}

/// The handle of the named parameter in `param_set`.
///
/// # Safety
///
/// `param_set` must be valid for the call.
pub(crate) unsafe fn param_handle(
    suites: &HostSuites,
    param_set: OfxParamSetHandle,
    name: &str,
) -> Result<OfxParamHandle> {
    let name = c_string(name)?;
    let mut param = core::ptr::null_mut();
    let mut props: OfxPropertySetHandle = core::ptr::null_mut();
    // SAFETY: `param_set` is valid per the caller contract; the name and out pointers live
    // for the call.
    check(unsafe {
        (suites.parameter.paramGetHandle)(param_set, name.as_ptr(), &raw mut param, &raw mut props)
    })?;
    Ok(param)
}

/// Sets kOfxParamPropEnabled on the named parameter of `param_set`.
///
/// # Safety
///
/// `param_set` must be valid for the call.
pub(super) unsafe fn set_enabled(
    suites: &HostSuites,
    param_set: OfxParamSetHandle,
    name: &str,
    enabled: bool,
) -> Result<()> {
    // SAFETY: forwarded from this function's contract.
    let param = unsafe { param_handle(suites, param_set, name) }?;
    let mut props: OfxPropertySetHandle = core::ptr::null_mut();
    // SAFETY: `param` was just returned by the host for this parameter set.
    check(unsafe { (suites.parameter.paramGetPropertySet)(param, &raw mut props) })?;
    Props::new(props, suites.property).set_int(OFX_PARAM_PROP_ENABLED, 0, enabled as c_int)
}
