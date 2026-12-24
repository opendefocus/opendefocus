//! The iris of the camera lens: what stopping down does to the bokeh besides making it smaller. Wide open the blades are
//! out of the way and the barrel cuts the discs; stopped down the blades show and turn, and the barrel no longer matters.
#[cfg(feature = "wgpu")]
use crate::datamodel::bokeh_creator;
use crate::datamodel::{Settings, defocus::DefocusMode, render::ResultMode};

/// Stops below wide open at which the blades have their full shape.
#[cfg(feature = "wgpu")]
const BLADE_STOPS: f32 = 1.0;

/// Returns how many times narrower the iris is than wide open, at least 1. `None` when it is off or no camera gives an
/// f-stop, as in 2D and Direct.
fn narrowing(settings: &Settings) -> Option<f32> {
    let defocus = &settings.defocus;
    let camera = defocus.circle_of_confusion.camera_data.as_ref()?;
    // The bokeh grid comes with its blur sizes in place of a depth map, but shows the lens at the f-stop of the camera.
    let measured = defocus.defocus_mode() == DefocusMode::Depth
        && (!defocus.use_direct_math || settings.render.result_mode() == ResultMode::BokehGrid);
    (defocus.iris.enable && measured)
        .then(|| (camera.f_stop / defocus.iris.wide_open_f_stop).max(1.0))
}

/// Returns how many times smaller the bokeh is than wide open, 1 without an iris.
pub(crate) fn opening(settings: &Settings) -> f32 {
    narrowing(settings).unwrap_or(1.0)
}

/// Returns the bokeh of `settings` as the iris shapes it: round wide open, with the blades at their own curvature from
/// [`BLADE_STOPS`] on, and turned a little further at every stop.
#[cfg(feature = "wgpu")]
pub(crate) fn bokeh(settings: &Settings) -> bokeh_creator::Settings {
    let mut bokeh = settings.bokeh;
    if let Some(narrowing) = narrowing(settings) {
        // A stop halves the light, so the diameter shrinks by the root of two.
        let stops = 2.0 * narrowing.log2();
        bokeh.curvature = 1.0 + (bokeh.curvature.min(1.0) - 1.0) * (stops / BLADE_STOPS).min(1.0);
        bokeh.angle += settings.defocus.iris.rotation_per_stop * stops;
    }
    bokeh
}

#[cfg(all(test, feature = "wgpu"))]
/// Tests of the three values that follow the f-stop.
mod tests {
    use super::*;
    use crate::datamodel::circle_of_confusion::CameraData;

    /// Settings of a camera at `f_stop` whose lens opens to f/1.4 and turns 10 degrees per stop.
    fn settings(f_stop: f32) -> Settings {
        let mut settings = Settings::default();
        settings.defocus.set_defocus_mode(DefocusMode::Depth);
        settings.defocus.circle_of_confusion.camera_data = Some(CameraData {
            f_stop,
            ..CameraData::default()
        });
        settings.defocus.iris.enable = true;
        settings.defocus.iris.wide_open_f_stop = 1.4;
        settings.defocus.iris.rotation_per_stop = 10.0;
        settings.bokeh.curvature = 0.2;
        settings.bokeh.angle = 5.0;
        settings
    }

    #[test]
    /// Verifies the opening, the curvature and the angle wide open, below it, half a stop down and two stops down.
    fn the_shape_follows_the_f_stop() {
        for (f_stop, opening_there, curvature, angle) in [
            (1.4, 1.0, 1.0, 5.0),
            (1.0, 1.0, 1.0, 5.0),
            (1.4 * 2.0_f32.powf(0.25), 2.0_f32.powf(0.25), 0.6, 10.0),
            (2.8, 2.0, 0.2, 25.0),
        ] {
            let settings = settings(f_stop);
            let shape = bokeh(&settings);
            assert!(
                (opening(&settings) - opening_there).abs() < 1.0e-5,
                "{f_stop}"
            );
            assert!((shape.curvature - curvature).abs() < 1.0e-5, "{f_stop}");
            assert!((shape.angle - angle).abs() < 1.0e-4, "{f_stop}");
        }
    }

    #[test]
    /// Verifies the shape stays as set without the switch, a camera or a depth that the f-stop works on.
    fn nothing_changes_without_an_f_stop() {
        let on = settings(8.0);
        let mut off = on.clone();
        off.defocus.iris.enable = false;
        let mut no_camera = on.clone();
        no_camera.defocus.circle_of_confusion.camera_data = None;
        let mut flat = on.clone();
        flat.defocus.set_defocus_mode(DefocusMode::Twod);
        let mut direct = on.clone();
        direct.defocus.use_direct_math = true;
        for settings in [off, no_camera, flat, direct] {
            assert_eq!(bokeh(&settings), settings.bokeh);
            assert_eq!(opening(&settings).to_bits(), 1.0_f32.to_bits());
        }
        assert_ne!(bokeh(&on), on.bokeh);
    }
}
