//! Renders a scene of HDR highlights behind blurred foreground shapes once plain and once with
//! each non-uniform lens effect, so the preview shows what every effect does and changes to it.
use super::{
    compare::{self, Difference},
    render::render_once,
    workload::Workload,
};
use crate::fixtures::scenes::exr::{self, Rgba};
use anyhow::Result;
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Width and height of the scene in pixels.
const SIZE: [usize; 2] = [640, 360];
/// Focal plane of the scene, in scene units.
const FOCAL_PLANE: f64 = 10.0;
/// `CoC` size of the camera: the `CoC` in pixels is `SIZE_PX * (focal / depth - 1)`.
const SIZE_PX: f64 = 100.0;
/// `CoC` in pixels of the far plane that holds the highlights.
const FAR_COC: f64 = 30.0;
/// Largest `CoC` the renderer may use.
const MAX_COC: f64 = 64.0;
/// Spacing of the highlights in pixels, horizontally and vertically.
const HIGHLIGHT_STEP: [usize; 2] = [80, 80];
/// Position of the first highlight.
const HIGHLIGHT_START: [usize; 2] = [40, 40];
/// Half size in pixels of a highlight.
const HIGHLIGHT_HALF: usize = 1;
/// Distance in pixels that a highlight keeps from the foreground.
const HIGHLIGHT_MARGIN: usize = 5;
/// Colours of the highlights, in turn.
const HIGHLIGHT_COLORS: [[f64; 3]; 3] =
    [[90.0, 60.0, 30.0], [30.0, 66.0, 90.0], [60.0, 60.0, 60.0]];
/// Colour of the far plane.
const FAR_COLOR: [f64; 3] = [0.05, 0.07, 0.1];
/// Colour of the foreground.
const NEAR_COLOR: [f64; 3] = [0.02, 0.015, 0.012];

/// The renders: the name, which is also the file stem below `head/`, `base/` and `diff/`, the
/// label in the comment and the `non_uniform` settings. Each effect is at its defaults, except
/// catseye, which at its default amount is too faint to see in the preview.
pub const EFFECTS: [(&str, &str, &str); 11] = [
    ("effect_plain", "No effect", "{}"),
    (
        "effect_catseye",
        "Catseye, amount 1",
        r#"{"catseye": {"enable": true, "amount": 1.0}}"#,
    ),
    (
        "effect_barndoors",
        "Barndoors",
        r#"{"barndoors": {"enable": true}}"#,
    ),
    (
        "effect_astigmatism",
        "Astigmatism",
        r#"{"astigmatism": {"enable": true}}"#,
    ),
    (
        "effect_axial_aberration",
        "Axial aberration",
        r#"{"axial_aberration": {"enable": true}}"#,
    ),
    (
        "effect_spherical_aberration",
        "Spherical aberration",
        r#"{"spherical_aberration": {"enable": true}}"#,
    ),
    (
        "effect_coma",
        "Coma",
        r#"{"coma": {"enable": true, "amount": 1.0}}"#,
    ),
    (
        "effect_shimmer",
        "Shimmer",
        r#"{"shimmer": {"enable": true}}"#,
    ),
    (
        "effect_field_curvature",
        "Field curvature, amount 30",
        r#"{"field_curvature": {"enable": true, "amount": 30.0}}"#,
    ),
    (
        "effect_focus_tilt",
        "Focus tilt, amount 30",
        r#"{"focus_tilt": {"enable": true, "amount": 30.0}}"#,
    ),
    (
        "effect_eclipsed_bokeh",
        "Eclipsed bokeh",
        r#"{"eclipsed_bokeh": true}"#,
    ),
];

/// The base render of one effect.
#[derive(Debug)]
pub struct BaseEffect {
    /// Name of the effect, as in [`EFFECTS`].
    pub name: &'static str,
    /// Difference of the base render against the head, or `None` when the base build could not
    /// render the effect; older builds do not know every option.
    pub difference: Option<Difference>,
}

/// Returns the near `CoC` in pixels of the foreground at pixel (`x`, `y`), or zero where there is
/// none: a wall, a bar, a ball near focus and a ring.
fn near_coc(x: f64, y: f64) -> f64 {
    let inside =
        |cx: f64, cy: f64, radius: f64| (x - cx).powi(2) + (y - cy).powi(2) < radius.powi(2);
    if x < 180.0 || (x - 300.0).abs() < 6.0 {
        14.0
    } else if inside(480.0, 120.0, 40.0) {
        8.0
    } else if inside(520.0, 260.0, 50.0) && !inside(520.0, 260.0, 30.0) {
        20.0
    } else {
        0.0
    }
}

/// Whether the foreground lies within the margin of the highlight centred at (`x`, `y`).
fn near_highlight(x: usize, y: usize) -> bool {
    let range = |center: usize, limit: usize| {
        center.saturating_sub(HIGHLIGHT_MARGIN)..=(center + HIGHLIGHT_MARGIN).min(limit - 1)
    };
    range(y, SIZE[1])
        .any(|row| range(x, SIZE[0]).any(|column| near_coc(column as f64, row as f64) > 0.0))
}

/// Returns the colour and depth images of the scene, row-major.
fn scene() -> (Vec<Rgba>, Vec<Rgba>) {
    let [width, height] = SIZE;
    let position = |index: usize| ((index % width) as f64, (index / width) as f64);
    let mut color: Vec<Rgba> = (0..width * height)
        .map(|index| {
            let (x, y) = position(index);
            let [red, green, blue] = if near_coc(x, y) > 0.0 {
                NEAR_COLOR
            } else {
                FAR_COLOR
            };
            [red, green, blue, 1.0]
        })
        .collect();
    let mut turn = 0;
    for y in (HIGHLIGHT_START[1]..height).step_by(HIGHLIGHT_STEP[1]) {
        for x in (HIGHLIGHT_START[0]..width).step_by(HIGHLIGHT_STEP[0]) {
            turn += 1;
            if near_highlight(x, y) {
                continue;
            }
            let [red, green, blue] = HIGHLIGHT_COLORS[turn % HIGHLIGHT_COLORS.len()];
            for row in y - HIGHLIGHT_HALF..=(y + HIGHLIGHT_HALF).min(height - 1) {
                for column in x - HIGHLIGHT_HALF..=(x + HIGHLIGHT_HALF).min(width - 1) {
                    color[row * width + column] = [red, green, blue, 1.0];
                }
            }
        }
    }
    let depth = (0..width * height)
        .map(|index| {
            let (x, y) = position(index);
            let near = near_coc(x, y);
            let coc = if near > 0.0 { near } else { -FAR_COC };
            let depth = FOCAL_PLANE / (1.0 + coc / SIZE_PX);
            [depth, depth, depth, 1.0]
        })
        .collect();
    (color, depth)
}

/// Writes the scene and its settings into `work` and returns one Accurate workload per effect.
///
/// # Errors
/// Fails when a file cannot be written.
fn workloads(work: &Path) -> Result<Vec<Workload>> {
    fs::create_dir_all(work)?;
    let (color, depth) = scene();
    let color_path = work.join("color.exr");
    let depth_path = work.join("depth.exr");
    fs::write(&color_path, exr::write(SIZE[0], SIZE[1], &color))?;
    fs::write(&depth_path, exr::write(SIZE[0], SIZE[1], &depth))?;
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut workloads = Vec::new();
    for (name, _, effect) in EFFECTS {
        let settings = json!({
            "defocus": {"defocus_mode": 1, "circle_of_confusion": {
                "size": SIZE_PX, "max_size": MAX_COC, "focal_plane": FOCAL_PLANE, "math": 0,
            }},
            "non_uniform": serde_json::from_str::<Value>(effect)?,
        });
        let settings_path = work.join(format!("{name}.json"));
        fs::write(&settings_path, serde_json::to_vec(&settings)?)?;
        workloads.push(Workload {
            name: name.to_owned(),
            args: vec![
                text(&color_path),
                "--depth".into(),
                text(&depth_path),
                "--settings".into(),
                text(&settings_path),
                "--quality".into(),
                "accurate".into(),
                "--render-mode".into(),
                "full".into(),
            ],
        });
    }
    Ok(workloads)
}

/// Renders every effect with the head build into `out/head`, and with the base build into
/// `out/base` with the differences in `out/diff` when a base is given. Returns the base results,
/// empty without a base.
///
/// # Errors
/// Fails when a head render fails or an image cannot be compared.
pub fn run(head: &Path, base: Option<&Path>, out: &Path) -> Result<Vec<BaseEffect>> {
    let work = out.join("effects_work");
    let workloads = workloads(&work)?;
    println!("Rendering the lens effects");
    let mut results = Vec::new();
    for ((name, _, _), workload) in EFFECTS.into_iter().zip(&workloads) {
        let (head_exr, _) = render_once(head, workload, &out.join("head"))?;
        let Some(base) = base else { continue };
        let difference = match render_once(base, workload, &out.join("base")) {
            Ok((base_exr, _)) => {
                let png = out.join("diff").join(format!("{name}.png"));
                Some(compare::compare(&base_exr, &head_exr, &png)?)
            }
            Err(error) => {
                println!("The base build did not render {name}: {error:#}");
                None
            }
        };
        results.push(BaseEffect { name, difference });
    }
    fs::remove_dir_all(&work).ok(); // scratch inputs only; leaving them behind is harmless
    Ok(results)
}

/// Tests for the scene generator.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that the scene has highlights clear of the foreground and the depths that give
    /// the intended `CoC`s.
    #[test]
    fn test_scene_has_highlights_behind_the_foreground() {
        let (color, depth) = scene();
        assert_eq!(color.len(), SIZE[0] * SIZE[1]);
        let highlights = color.iter().filter(|pixel| pixel[0] > 1.0).count();
        assert!(highlights >= 9 * 16, "{highlights} highlight pixels");
        let coc = |index: usize| SIZE_PX * (FOCAL_PLANE / depth[index][0] - 1.0);
        assert!((coc(0) - 14.0).abs() < 1e-9);
        assert!((coc(SIZE[0] - 1) + FAR_COC).abs() < 1e-9);
        for (index, pixel) in color.iter().enumerate() {
            if pixel[0] > 1.0 {
                assert!(coc(index) < 0.0, "highlight on the foreground at {index}");
            }
        }
    }

    /// Verifies that each workload enables its own effect only, in Accurate.
    #[test]
    fn test_workloads_enable_one_effect_each() {
        let folder = tempfile::tempdir().unwrap();
        let workloads = workloads(folder.path()).unwrap();
        assert_eq!(workloads.len(), EFFECTS.len());
        let settings = |index: usize| -> Value {
            serde_json::from_slice(&fs::read(&workloads[index].args[4]).unwrap()).unwrap()
        };
        assert_eq!(settings(0)["non_uniform"], json!({}));
        assert_eq!(settings(1)["non_uniform"]["catseye"]["enable"], true);
        assert_eq!(
            settings(5)["non_uniform"]["spherical_aberration"]["enable"],
            true
        );
        assert_eq!(settings(7)["non_uniform"]["shimmer"]["enable"], true);
        assert_eq!(settings(9)["non_uniform"]["focus_tilt"]["enable"], true);
        assert_eq!(settings(10)["non_uniform"]["eclipsed_bokeh"], true);
        assert!(
            workloads
                .iter()
                .all(|workload| workload.args[6] == "accurate")
        );
    }
}
