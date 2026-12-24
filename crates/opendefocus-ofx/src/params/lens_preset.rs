//! Applies a lens preset to the parameters of the host, and shows Custom once a preset is edited.

use opendefocus::{LENS_PRESETS, LensPreset};

use super::{
    FilterMode, HostSuites, OfxParamSetHandle, OfxTime, ParamValue, Result, Settings, c_int, check,
    default_settings, param_get_i32, param_handle, read_settings, stored_suites,
};

/// Name of the parameter that chooses the lens preset.
pub const LENS_PRESET_PARAM: &str = "lensPreset";

/// Reads the value of a parameter out of the settings: the reverse of [`super::ParamDef::apply`].
type Read = fn(&Settings) -> ParamValue;

/// Every parameter a lens preset sets, with its value in the settings.
const LENS_VALUES: &[(&str, Read)] = &[
    ("inverseForeground", |s| {
        ParamValue::Bool(s.non_uniform.inverse_foreground)
    }),
    ("bokehFilterType", |s| {
        ParamValue::Choice(match s.render.filter.mode() {
            FilterMode::Simple => 0,
            FilterMode::BokehCreator => 1 + s.bokeh.filter_type,
            FilterMode::Image => 3,
        })
    }),
    ("bokehRadius", |s| double(s.bokeh.radius)),
    ("bokehRingColor", |s| double(s.bokeh.ring_color)),
    ("bokehInnerColor", |s| double(s.bokeh.inner_color)),
    ("bokehRingSize", |s| double(s.bokeh.ring_size)),
    ("bokehOuterBlur", |s| double(s.bokeh.outer_blur)),
    ("bokehInnerBlur", |s| double(s.bokeh.inner_blur)),
    ("bokehBlades", |s| int(s.bokeh.blades)),
    ("bokehAngle", |s| double(s.bokeh.angle)),
    ("bokehCurvature", |s| double(s.bokeh.curvature)),
    ("bokehAspectRatio", |s| double(s.bokeh.aspect_ratio)),
    ("bokehNoiseSize", |s| double(s.bokeh.noise.size)),
    ("bokehNoiseIntensity", |s| double(s.bokeh.noise.intensity)),
    ("bokehNoiseOctaves", |s| int(s.bokeh.noise.octaves)),
    ("bokehNoiseSeed", |s| int(s.bokeh.noise.seed)),
    ("bokehRingsCount", |s| int(s.bokeh.rings.count)),
    ("bokehRingsIntensity", |s| double(s.bokeh.rings.intensity)),
    ("catseyeEnable", |s| {
        ParamValue::Bool(s.non_uniform.catseye.enable)
    }),
    ("catseyeAmount", |s| double(s.non_uniform.catseye.amount)),
    ("catseyeGamma", |s| double(s.non_uniform.catseye.gamma)),
    ("catseyeSoftness", |s| {
        double(s.non_uniform.catseye.softness)
    }),
    ("catseyeInverse", |s| {
        ParamValue::Bool(s.non_uniform.catseye.inverse)
    }),
    ("catseyeStart", |s| double(s.non_uniform.catseye.start)),
    ("catseyeEnd", |s| double(s.non_uniform.catseye.end)),
    ("axialAberrationEnable", |s| {
        ParamValue::Bool(s.non_uniform.axial_aberration.enable)
    }),
    ("axialAberrationAmount", |s| {
        double(s.non_uniform.axial_aberration.amount)
    }),
    ("axialAberrationColorType", |s| {
        ParamValue::Choice(s.non_uniform.axial_aberration.color_type)
    }),
    ("axialAberrationFrontColor", |s| {
        color(s.non_uniform.axial_aberration.front_color)
    }),
    ("axialAberrationBackColor", |s| {
        color(s.non_uniform.axial_aberration.back_color)
    }),
    ("sphericalAberrationEnable", |s| {
        ParamValue::Bool(s.non_uniform.spherical_aberration.enable)
    }),
    ("sphericalAberrationAmount", |s| {
        double(s.non_uniform.spherical_aberration.amount)
    }),
    ("comaEnable", |s| {
        ParamValue::Bool(s.non_uniform.coma.enable)
    }),
    ("comaAmount", |s| double(s.non_uniform.coma.amount)),
    ("shimmerEnable", |s| {
        ParamValue::Bool(s.non_uniform.shimmer.enable)
    }),
    ("shimmerAmount", |s| double(s.non_uniform.shimmer.amount)),
    ("shimmerColor", |s| double(s.non_uniform.shimmer.color)),
    ("shimmerRainbow", |s| double(s.non_uniform.shimmer.rainbow)),
    ("shimmerSoftness", |s| {
        double(s.non_uniform.shimmer.softness)
    }),
    ("shimmerScale", |s| double(s.non_uniform.shimmer.scale)),
    ("shimmerAngle", |s| double(s.non_uniform.shimmer.angle)),
    ("shimmerSeed", |s| int(s.non_uniform.shimmer.seed)),
    ("fieldCurvatureEnable", |s| {
        ParamValue::Bool(s.non_uniform.field_curvature.enable)
    }),
    ("fieldCurvatureAmount", |s| {
        double(s.non_uniform.field_curvature.amount)
    }),
    ("astigmatismEnable", |s| {
        ParamValue::Bool(s.non_uniform.astigmatism.enable)
    }),
    ("astigmatismAmount", |s| {
        double(s.non_uniform.astigmatism.amount)
    }),
    ("astigmatismGamma", |s| {
        double(s.non_uniform.astigmatism.gamma)
    }),
    ("barndoorsEnable", |s| {
        ParamValue::Bool(s.non_uniform.barndoors.enable)
    }),
    ("barndoorsAmount", |s| {
        double(s.non_uniform.barndoors.amount)
    }),
    ("barndoorsGamma", |s| double(s.non_uniform.barndoors.gamma)),
    ("barndoorsInverse", |s| {
        ParamValue::Bool(s.non_uniform.barndoors.inverse)
    }),
    ("barndoorsTop", |s| double(s.non_uniform.barndoors.top)),
    ("barndoorsBottom", |s| {
        double(s.non_uniform.barndoors.bottom)
    }),
    ("barndoorsLeft", |s| double(s.non_uniform.barndoors.left)),
    ("barndoorsRight", |s| double(s.non_uniform.barndoors.right)),
    ("waterDropsEnable", |s| {
        ParamValue::Bool(s.post.water_drops.enable)
    }),
    ("waterDropsAmount", |s| double(s.post.water_drops.amount)),
    ("waterDropsSize", |s| double(s.post.water_drops.size)),
    ("waterDropsFineDrops", |s| {
        double(s.post.water_drops.fine_drops)
    }),
    ("waterDropsIrregularity", |s| {
        double(s.post.water_drops.irregularity)
    }),
    ("waterDropsRunning", |s| double(s.post.water_drops.running)),
    ("waterDropsSpeed", |s| double(s.post.water_drops.speed)),
    ("waterDropsAngle", |s| double(s.post.water_drops.angle)),
    ("waterDropsRefraction", |s| {
        double(s.post.water_drops.refraction)
    }),
    ("waterDropsDispersion", |s| {
        double(s.post.water_drops.dispersion)
    }),
    ("waterDropsEdges", |s| double(s.post.water_drops.edges)),
    ("waterDropsAutoBlur", |s| {
        ParamValue::Bool(s.post.water_drops.auto_blur)
    }),
    ("waterDropsDistance", |s| {
        double(s.post.water_drops.distance)
    }),
    ("waterDropsBlur", |s| double(s.post.water_drops.blur)),
    ("waterDropsBrightness", |s| {
        double(s.post.water_drops.brightness)
    }),
    ("waterDropsSeed", |s| int(s.post.water_drops.seed)),
    ("wetLensEnable", |s| {
        ParamValue::Bool(s.post.wet_lens.enable)
    }),
    ("wetLensThreshold", |s| double(s.post.wet_lens.threshold)),
    ("wetLensAmount", |s| double(s.post.wet_lens.amount)),
    ("wetLensFlares", |s| double(s.post.wet_lens.flares)),
    ("wetLensFlareSize", |s| double(s.post.wet_lens.flare_size)),
    ("wetLensVariation", |s| double(s.post.wet_lens.variation)),
    ("wetLensDetail", |s| double(s.post.wet_lens.detail)),
    ("wetLensPlanes", |s| double(s.post.wet_lens.planes)),
    ("wetLensPlaneCount", |s| int(s.post.wet_lens.plane_count)),
    ("wetLensPlaneSize", |s| double(s.post.wet_lens.plane_size)),
    ("wetLensStreaks", |s| double(s.post.wet_lens.streaks)),
    ("wetLensDrops", |s| double(s.post.wet_lens.drops)),
    ("wetLensDropSize", |s| double(s.post.wet_lens.drop_size)),
    ("wetLensSpeed", |s| double(s.post.wet_lens.speed)),
    ("wetLensSeed", |s| int(s.post.wet_lens.seed)),
    ("lateralChromaticAberrationEnable", |s| {
        ParamValue::Bool(s.post.lateral_chromatic_aberration.enable)
    }),
    ("lateralChromaticAberrationAmount", |s| {
        double(s.post.lateral_chromatic_aberration.amount)
    }),
    ("lateralChromaticAberrationGamma", |s| {
        double(s.post.lateral_chromatic_aberration.gamma)
    }),
    ("diffusionEnable", |s| {
        ParamValue::Bool(s.post.diffusion.enable)
    }),
    ("diffusionAmount", |s| double(s.post.diffusion.amount)),
    ("diffusionSize", |s| double(s.post.diffusion.size)),
    ("bloomEnable", |s| ParamValue::Bool(s.post.bloom.enable)),
    ("bloomAmount", |s| double(s.post.bloom.amount)),
    ("bloomSize", |s| double(s.post.bloom.size)),
    ("bloomThreshold", |s| double(s.post.bloom.threshold)),
    ("vignettingEnable", |s| {
        ParamValue::Bool(s.post.vignetting.enable)
    }),
    ("vignettingAmount", |s| double(s.post.vignetting.amount)),
    ("vignettingStart", |s| double(s.post.vignetting.start)),
    ("vignettingFalloff", |s| double(s.post.vignetting.falloff)),
];

/// The host value of a floating-point setting.
fn double(value: f32) -> ParamValue {
    ParamValue::Double(value.into())
}

/// The host value of a whole-number setting. The presets hold no number beyond the range of the host.
fn int(value: u32) -> ParamValue {
    ParamValue::Int(value as i32)
}

/// The host value of a colour setting.
fn color(channels: [f32; 3]) -> ParamValue {
    ParamValue::Color(channels.map(f64::from))
}

/// Returns the preset the user chose, or `None` for Custom.
///
/// # Safety
///
/// `param_set` must be valid for the call.
unsafe fn chosen(
    suites: &HostSuites,
    param_set: OfxParamSetHandle,
) -> Result<Option<&'static LensPreset>> {
    // SAFETY: forwarded from this function's contract.
    let choice = param_get_i32(
        unsafe { param_handle(suites, param_set, LENS_PRESET_PARAM) }?,
        0.0,
    )?;
    let index = usize::try_from(choice).ok().and_then(|i| i.checked_sub(1));
    Ok(index.and_then(|index| LENS_PRESETS.get(index)))
}

/// Writes the values of the chosen preset into the parameters of its look, as one step of the host's undo.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host rejects a call.
///
/// # Safety
///
/// `param_set` must be the parameter set of the effect instance, valid for the call.
pub unsafe fn apply_lens_preset(param_set: OfxParamSetHandle) -> Result<()> {
    let suites = stored_suites()?;
    // SAFETY: forwarded from this function's contract.
    let Some(preset) = unsafe { chosen(&suites, param_set) }? else {
        return Ok(());
    };
    let mut settings = default_settings();
    preset.apply(&mut settings);
    // SAFETY: `param_set` is valid per this function's contract, and the name is a literal.
    check(unsafe { (suites.parameter.paramEditBegin)(param_set, c"Lens Preset".as_ptr()) })?;
    let written = LENS_VALUES.iter().try_for_each(|(name, read)| {
        // SAFETY: as above.
        unsafe { set_value(&suites, param_set, name, read(&settings)) }
    });
    // SAFETY: as above. The edit is closed after a failed write too.
    let closed = check(unsafe { (suites.parameter.paramEditEnd)(param_set) });
    written.and(closed)
}

/// Shows Custom in the choice once the parameters at `time` no longer have the look of the chosen preset.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host rejects a call.
///
/// # Safety
///
/// As for [`apply_lens_preset`].
pub unsafe fn sync_lens_preset(param_set: OfxParamSetHandle, time: OfxTime) -> Result<()> {
    let suites = stored_suites()?;
    // SAFETY: forwarded from this function's contract.
    let Some(preset) = unsafe { chosen(&suites, param_set) }? else {
        return Ok(());
    };
    // SAFETY: as above.
    if preset.matches(&unsafe { read_settings(param_set, time) }?) {
        return Ok(());
    }
    // SAFETY: as above.
    unsafe { set_value(&suites, param_set, LENS_PRESET_PARAM, ParamValue::Choice(0)) }
}

/// Sets the parameter `name` to `value`, as if the user had typed it.
///
/// # Safety
///
/// `param_set` must be valid for the call and `value` of the kind of the parameter.
unsafe fn set_value(
    suites: &HostSuites,
    param_set: OfxParamSetHandle,
    name: &str,
    value: ParamValue,
) -> Result<()> {
    // SAFETY: forwarded from this function's contract.
    let param = unsafe { param_handle(suites, param_set, name) }?;
    let set = suites.parameter.paramSetValue;
    // SAFETY: `paramSetValue` is declared as `(OfxParamHandle, ...)`. It takes one `double` for a floating-point
    // parameter, three for a colour, and one `int` for the others.
    check(unsafe {
        match value {
            ParamValue::Double(value) => set(param, value),
            ParamValue::Color([red, green, blue]) => set(param, red, green, blue),
            ParamValue::Int(value) | ParamValue::Choice(value) => set(param, value),
            ParamValue::Bool(value) => set(param, c_int::from(value)),
        }
    })
}

/// Tests that the parameters carry a preset over completely.
#[cfg(test)]
mod tests {
    use super::super::{PARAMS, ParamKind, page_of};
    use super::*;

    /// The parameters on the pages of a look that a preset leaves alone, apart from its own choice.
    const LEFT_ALONE: &[&str] = &[
        "eclipsedBokeh",
        "focusTiltEnable",
        "focusTiltAmount",
        "focusTiltAngle",
        "lensDirtEnable",
        "lensDirtAmount",
        "lensDirtSize",
        "lensDirtShift",
        "waterDropsMap",
    ];

    /// Checks that a preset writes every parameter of the Bokeh, Non-Uniform and Post tabs, but for those it leaves
    /// alone, and no other.
    #[test]
    fn a_preset_writes_the_parameters_of_its_tabs() {
        let mut expected: Vec<&str> = PARAMS
            .iter()
            .filter(|def| {
                let page = page_of(def.group);
                matches!(page, Some("pageBokeh" | "pageNonUniform" | "pagePost"))
            })
            .map(|def| def.name)
            .filter(|name| *name != LENS_PRESET_PARAM && !LEFT_ALONE.contains(name))
            .collect();
        let mut written: Vec<&str> = LENS_VALUES.iter().map(|(name, _)| *name).collect();
        expected.sort_unstable();
        written.sort_unstable();
        assert_eq!(written, expected);
    }

    /// Checks that every value of every preset is within the hard limits of its parameter, as a host would clamp it.
    #[test]
    fn every_preset_is_within_the_limits_of_the_parameters() {
        for preset in LENS_PRESETS {
            let mut settings = default_settings();
            preset.apply(&mut settings);
            for (name, read) in LENS_VALUES {
                let def = PARAMS.iter().find(|def| def.name == *name);
                let within = match (def.map(|def| def.kind), read(&settings)) {
                    (Some(ParamKind::Double { min, max, .. }), ParamValue::Double(value)) => {
                        // The settings are `f32`: a limit such as 0.001 is not exact in them.
                        (min as f32..=max as f32).contains(&(value as f32))
                    }
                    (Some(ParamKind::Int { min, max, .. }), ParamValue::Int(value)) => {
                        (min..=max).contains(&value)
                    }
                    _ => true,
                };
                assert!(within, "{}: {name} is out of range", preset.name);
            }
        }
    }

    /// Checks that the choice lists Custom and then every preset, in order.
    #[test]
    fn the_choice_names_every_preset() {
        let row = PARAMS.iter().find(|def| def.name == LENS_PRESET_PARAM);
        let Some(ParamKind::Choice { options, .. }) = row.map(|def| def.kind) else {
            panic!("the lens preset is a choice");
        };
        let names: Vec<&str> = LENS_PRESETS.iter().map(|preset| preset.name).collect();
        assert_eq!(options[0], "Custom");
        assert_eq!(options[1..], names[..]);
    }

    /// Checks that writing the values of a preset into the parameters gives the same settings as the preset itself,
    /// from parameters that all had another value.
    #[test]
    fn the_parameters_carry_every_preset() {
        let mut other = default_settings();
        for def in PARAMS
            .iter()
            .filter(|def| LENS_VALUES.iter().any(|(name, _)| *name == def.name))
        {
            let value = match def.kind {
                ParamKind::Double { min, .. } => ParamValue::Double(min + 0.123),
                ParamKind::Int { max, .. } => ParamValue::Int(max),
                ParamKind::Bool { default } => ParamValue::Bool(!default),
                ParamKind::Choice { .. } => ParamValue::Choice(2),
                ParamKind::Color { .. } => ParamValue::Color([0.1, 0.2, 0.3]),
            };
            (def.apply)(&mut other, value);
        }
        for preset in LENS_PRESETS {
            let mut expected = default_settings();
            preset.apply(&mut expected);
            let mut carried = other.clone();
            for (name, read) in LENS_VALUES {
                let def = PARAMS.iter().find(|def| def.name == *name);
                let def = def.unwrap_or_else(|| panic!("{name} is a parameter"));
                (def.apply)(&mut carried, read(&expected));
            }
            assert_eq!(carried, expected, "{}", preset.name);
        }
    }
}
