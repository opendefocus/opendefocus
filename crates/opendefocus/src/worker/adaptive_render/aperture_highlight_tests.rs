//! Hardware test that Fast draws a highlight behind a generated aperture as Accurate does, without a dot pattern and
//! with the opaque frame's alpha.
use ndarray::{Array2, Array3, Axis};

use crate::{
    OpenDefocusRenderer,
    datamodel::{
        Settings,
        defocus::DefocusMode,
        render::{FilterMode, Quality},
    },
};

/// Frame height in pixels.
const HEIGHT: usize = 180;
/// Frame width in pixels.
const WIDTH: usize = 240;
/// Brightness of the highlight.
const PEAK: f32 = 1000.0;
/// Depth of every pixel, which puts the whole frame out of focus.
const DEPTH: f32 = 0.55;
/// Focal plane of the render.
const FOCAL_PLANE: f32 = 0.4;
/// Blur size of the render.
const SIZE: f32 = 80.0;
/// Aspect ratio of the generated aperture.
const ASPECT: f32 = 0.5;
/// Share of the highlight's energy that Fast may differ from Accurate by.
const ENERGY_TOLERANCE: f32 = 0.01;
/// Share of the bokeh's extent along each axis that Fast may differ from Accurate by.
const EXTENT_TOLERANCE: f32 = 0.15;
/// Share of Accurate's peak above which a pixel belongs to the bokeh.
const BOKEH_LEVEL: f32 = 0.1;
/// Largest mean difference to Accurate inside the bokeh, relative to Accurate's mean there: a dot pattern exceeds it.
const PATTERN_TOLERANCE: f32 = 0.1;
/// Largest difference of the alpha of the opaque frame from 1.
const ALPHA_TOLERANCE: f32 = 1e-6;

/// Renders one bright pixel on opaque black behind a generated aperture at `quality` and returns the green channel.
///
/// # Panics
///
/// Panics if the alpha of the opaque frame moves away from 1.
async fn render(quality: Quality) -> Array2<f32> {
    let mut settings = Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    let coc = &mut settings.defocus.circle_of_confusion;
    (coc.size, coc.max_size, coc.focal_plane) = (SIZE, SIZE, FOCAL_PLANE);
    settings.render.filter.set_mode(FilterMode::BokehCreator);
    settings.bokeh.aspect_ratio = ASPECT;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.render.gui = false;
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::zeros((HEIGHT, WIDTH, 4));
    image.index_axis_mut(Axis(2), 3).fill(1.0);
    image
        .slice_mut(ndarray::s![HEIGHT / 2, WIDTH / 2, ..3])
        .fill(PEAK);
    let depth = Array2::from_elem((HEIGHT, WIDTH), DEPTH);
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    for &alpha in image.index_axis(Axis(2), 3) {
        assert!(
            (alpha - 1.0).abs() <= ALPHA_TOLERANCE,
            "{quality:?}: alpha {alpha}"
        );
    }
    image.index_axis(Axis(2), 1).to_owned()
}

/// Returns the number of rows and columns that hold a pixel above `level`.
fn extent(image: &Array2<f32>, level: f32) -> [f32; 2] {
    [Axis(1), Axis(0)].map(|axis| {
        image
            .map_axis(axis, |line| line.iter().any(|&value| value > level))
            .iter()
            .filter(|&&hit| hit)
            .count() as f32
    })
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A highlight behind a generated aperture keeps its energy, extent and fill in Fast; the sampled gather drew it
/// wider and as a dot pattern.
async fn hardware_fast_draws_aperture_highlights_like_accurate() {
    let accurate = render(Quality::Accurate).await;
    let fast = render(Quality::Unified).await;
    let energy = fast.sum() / accurate.sum();
    assert!(
        (energy - 1.0).abs() <= ENERGY_TOLERANCE,
        "energy ratio {energy}"
    );
    let level = BOKEH_LEVEL * accurate.fold(0.0f32, |peak, &value| peak.max(value));
    for (fast, accurate) in extent(&fast, level)
        .into_iter()
        .zip(extent(&accurate, level))
    {
        assert!(
            (fast / accurate - 1.0).abs() <= EXTENT_TOLERANCE,
            "extent {fast} against {accurate}"
        );
    }
    let (difference, total) = fast
        .iter()
        .zip(&accurate)
        .filter(|&(_, &reference)| reference > level)
        .fold((0.0, 0.0), |(difference, total), (&value, &reference)| {
            (difference + (value - reference).abs(), total + reference)
        });
    assert!(
        difference / total <= PATTERN_TOLERANCE,
        "pattern {}",
        difference / total
    );
}
