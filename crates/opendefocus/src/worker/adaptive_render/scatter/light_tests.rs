//! Hardware test that a light of several pixels, such as a lit window, has the same disc in both qualities. The samples of
//! Unified drew it with squares, which showed as steps and dots along a thin ring or a cut edge.
use crate::OpenDefocusRenderer;
use crate::datamodel::{
    Settings, UVector2, Vector2,
    defocus::DefocusMode,
    render::{FilterMode, Quality},
};
use ndarray::{Array2, Array3, s};

/// Side of the frame, large enough that the lens hardly changes across one disc.
const SIDE: usize = 640;
/// Rows and columns of the window.
const WINDOW: [std::ops::Range<usize>; 2] = [300..311, 200..209];
/// Largest blur radius that the lens allows. The coarser samples come from here, not from the blur itself.
const MAX_RADIUS: f32 = 140.0;
/// Rows and columns around the window that are compared.
const AROUND: [std::ops::Range<usize>; 2] = [220..390, 120..290];
/// Blur radius in pixels.
const RADIUS: f32 = 48.0;
/// Largest root mean square of the difference between the qualities, as a share of the brightest pixel. The samples gave
/// 0.017 with the ring and 0.060 with the cut disc.
const AGREEMENT: f32 = 0.012;

/// Renders a window of moderate light at `quality` through the lens that `look` sets up, and returns the green channel.
async fn render(quality: Quality, look: fn(&mut Settings)) -> Array2<f32> {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: SIDE as u32,
        y: SIDE as u32,
    };
    settings.render.center = Vector2 {
        x: SIDE as f32 * 0.5,
        y: SIDE as f32 * 0.5,
    };
    settings.render.gui = false;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = MAX_RADIUS;
    look(&mut settings);
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::from_elem((SIDE, SIDE, 4), 0.02);
    let [rows, columns] = WINDOW;
    image.slice_mut(s![rows, columns, ..3]).fill(1.2);
    image.slice_mut(s![.., .., 3]).fill(1.0);
    let depth = Array2::from_elem((SIDE, SIDE), -RADIUS);
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    let [rows, columns] = AROUND;
    image.slice_move(s![rows, columns, 1])
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The disc of a window agrees between the qualities at every pixel, with a thin ring and with a cut, stretched disc.
async fn hardware_the_disc_of_a_window_agrees_between_qualities() {
    let looks: [(&str, fn(&mut Settings)); 2] = [
        ("ring", |settings| {
            settings.render.filter.set_mode(FilterMode::BokehCreator);
            settings.bokeh.inner_color = 0.25;
            settings.bokeh.ring_size = 0.045;
        }),
        ("cut", |settings| {
            settings.non_uniform.catseye.enable = true;
            settings.non_uniform.catseye.amount = 1.1;
            settings.non_uniform.astigmatism.enable = true;
            settings.non_uniform.astigmatism.amount = -1.0;
        }),
    ];
    for (name, look) in looks {
        let accurate = render(Quality::Accurate, look).await;
        let unified = render(Quality::Unified, look).await;
        let brightest = accurate.iter().copied().fold(0.0, f32::max);
        let squares = accurate.iter().zip(&unified).map(|(a, u)| (a - u).powi(2));
        let difference = (squares.sum::<f32>() / accurate.len() as f32).sqrt() / brightest;
        assert!(difference < AGREEMENT, "{name}: {difference}");
    }
}
