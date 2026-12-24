//! Control panel of the viewer: a side panel on wide windows or a bottom sheet on phones, with
//! the defocus, bokeh, non-uniform and post settings tabs and the render row.

use super::{DefocusMode, FilterMode, FilterType, Quality, ResultMode, Viewer, choose, egui};
use crate::{
    theme::{self, MUTED, TEXT},
    widgets::{logo, primary_button, section, tabs},
};
use opendefocus::datamodel::{
    circle_of_confusion::{CameraData, WorldUnit},
    non_uniform::AxialAberrationType,
};

/// Size of the logo in the panel header, in points.
const HEADER_LOGO: f32 = 26.0;
/// Window width below which the controls move from the side into a bottom sheet, in points.
pub(super) const COMPACT_WIDTH: f32 = 700.0;
/// Default width of the side panel, in points.
const SIDE_PANEL_WIDTH: f32 = 344.0;
/// Share of the window height the bottom sheet opens at.
const SHEET_SHARE: f32 = 0.45;
/// Largest share of the window height the bottom sheet can be dragged to, so the image stays
/// visible.
const SHEET_MAX_SHARE: f32 = 0.8;
/// Smallest height of the bottom sheet, in points: the header, the tabs, a few controls and
/// the render row. It also covers the first web frame, which can report a too small window.
const SHEET_MIN_HEIGHT: f32 = 260.0;
/// Space between the scrolling controls and the pinned render row, in points.
const RENDER_ROW_GAP: i8 = 10;

/// Draws a slider clamped to `range` with `label`, returning true if the value changed.
fn slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    label: &str,
) -> bool {
    ui.add(egui::Slider::new(value, range).text(label))
        .changed()
}

/// Draws a slider labelled `label` whose value may leave `range`, returning true if it changed.
///
/// The range only guides the slider; typed or dragged values outside it are kept, so the
/// setting is not limited to the displayed range.
fn slider_unclamped(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    label: &str,
) -> bool {
    ui.add(
        egui::Slider::new(value, range)
            .clamping(egui::SliderClamping::Never)
            .text(label),
    )
    .changed()
}

impl Viewer {
    /// Draws the control panel: on the right of a wide window, or as a resizable bottom sheet
    /// when `compact`, which the toolbar's Controls toggle opens and closes.
    pub(super) fn controls_panel(&mut self, ui: &mut egui::Ui, compact: bool) {
        let frame = egui::Frame::side_top_panel(ui.style())
            .inner_margin(egui::Margin::same(theme::PANEL_MARGIN));
        if compact {
            let height = ui.max_rect().height();
            let mut open = self.controls_open;
            egui::Panel::bottom("controls_sheet")
                .frame(frame)
                .resizable(true)
                .min_size(SHEET_MIN_HEIGHT)
                .default_size((height * SHEET_SHARE).max(SHEET_MIN_HEIGHT))
                .max_size((height * SHEET_MAX_SHARE).max(SHEET_MIN_HEIGHT))
                .show_collapsible(ui, &mut open, |ui| self.controls_contents(ui));
            self.controls_open = open;
        } else {
            egui::Panel::right("controls")
                .frame(frame)
                .default_size(SIDE_PANEL_WIDTH)
                .show(ui, |ui| self.controls_contents(ui));
        }
    }

    /// Draws the render row pinned at the bottom of the panel and the scrolling controls above.
    fn controls_contents(&mut self, ui: &mut egui::Ui) {
        // Settings stay editable during a render so a drag is not cut off when one starts.
        let editable = !self.busy || self.rendering;
        let render_frame = egui::Frame::new().inner_margin(egui::Margin {
            top: RENDER_ROW_GAP,
            ..Default::default()
        });
        egui::Panel::bottom("render")
            .frame(render_frame)
            .show(ui, |ui| {
                ui.add_enabled_ui(editable, |ui| self.render_controls(ui));
            });
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_enabled_ui(editable, |ui| self.controls(ui));
        });
    }

    /// Draws the control panel header, the tab selector and the selected tab.
    ///
    /// Settings changes mark the result as dirty.
    pub(super) fn controls(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal(|ui| {
            logo(ui, HEADER_LOGO);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    egui::RichText::new("OpenDefocus")
                        .heading()
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    egui::RichText::new("Adaptive GPU renderer")
                        .small()
                        .color(MUTED),
                );
            });
        });
        ui.add_space(10.0);
        tabs(
            ui,
            &mut self.tab,
            &["Defocus", "Bokeh", "Non-uniform", "Post"],
        );
        changed |= match self.tab {
            1 => self.bokeh_controls(ui),
            2 => self.non_uniform_controls(ui),
            3 => self.post_controls(ui),
            _ => self.defocus_controls(ui),
        };
        if changed {
            self.mark_dirty();
        }
    }

    /// Draws the render row pinned under the controls: the auto-render switch and the button
    /// that renders and measures again.
    pub(super) fn render_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.auto_render, "Auto render");
            let render = primary_button(ui, self.can_render(), "Render")
                .on_hover_text("Render and measure again. The time covers the requested region; it excludes loading, renderer initialization and viewer conversion.");
            if render.clicked() {
                self.render_requested = true;
            }
        });
    }

    /// Draws the defocus tab: mode, math, quality, focus and CoC sliders, and camera settings.
    ///
    /// Returns true if any setting changed.
    fn defocus_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        section(ui, "Mode");
        let mut mode = self.settings.defocus.defocus_mode();
        let modes = if self.depth_name.is_some() {
            vec![(DefocusMode::Twod, "2D"), (DefocusMode::Depth, "Depth")]
        } else {
            vec![(DefocusMode::Twod, "2D")]
        };
        changed |= choose(ui, "mode", &mut mode, &modes);
        self.settings.defocus.set_defocus_mode(mode);
        changed |= self.math_controls(ui, mode);
        changed |= self.quality_controls(ui);
        changed |= self.coc_controls(ui, mode);
        changed |= self.camera_controls(ui, mode);
        section(ui, "Scale");
        let defocus = &mut self.settings.defocus;
        changed |= slider(
            ui,
            &mut defocus.circle_of_confusion.pixel_aspect,
            0.25..=4.0,
            "pixel aspect",
        );
        changed |= slider(
            ui,
            &mut defocus.size_multiplier,
            0.0..=4.0,
            "size multiplier",
        );
        section(ui, "Highlight boost");
        let boost = &mut defocus.highlight_boost;
        changed |= ui
            .checkbox(&mut boost.enable, "Enable highlight boost")
            .changed();
        ui.add_enabled_ui(boost.enable, |ui| {
            changed |= slider(ui, &mut boost.amount, 0.0..=50.0, "boost amount");
            changed |= slider(ui, &mut boost.threshold, 0.0..=2.0, "boost threshold");
            changed |= slider(ui, &mut boost.maximum, 0.0..=100.0, "boost maximum");
            changed |= slider(ui, &mut boost.adapt, 0.0..=1.0, "boost adapt");
        });
        changed
    }

    /// Draws the focal-plane overlay switch and, in depth mode, the CoC math and world unit choices.
    ///
    /// Returns true if any setting changed.
    fn math_controls(&mut self, ui: &mut egui::Ui, mode: DefocusMode) -> bool {
        let mut changed = false;
        let defocus = &mut self.settings.defocus;
        if mode == DefocusMode::Depth {
            let mut overlay = self.settings.render.result_mode() == ResultMode::FocalPlaneSetup;
            changed |= ui.checkbox(&mut overlay, "Focal-plane setup").changed();
            self.settings.render.set_result_mode(if overlay {
                ResultMode::FocalPlaneSetup
            } else {
                ResultMode::Result
            });
            if overlay {
                changed |= ui
                    .checkbox(&mut defocus.show_image, "Overlay on image")
                    .changed();
            }
        } else {
            self.settings.render.set_result_mode(ResultMode::Result);
        }
        if mode == DefocusMode::Depth {
            let mut math = if defocus.use_direct_math {
                2
            } else {
                defocus.circle_of_confusion.math
            };
            changed |= choose(
                ui,
                "math",
                &mut math,
                &[(0, "Real"), (1, "1/Z"), (2, "Direct (radius px)")],
            );
            defocus.use_direct_math = math == 2;
            if math == 2 {
                defocus.circle_of_confusion.camera_data = None;
            }
            if math != 2 {
                defocus.circle_of_confusion.math = math;
            }
            if let Some(camera) = &mut defocus.circle_of_confusion.camera_data {
                let mut unit = camera.world_unit();
                changed |= choose(
                    ui,
                    "world unit",
                    &mut unit,
                    &[
                        (WorldUnit::Mm, "mm"),
                        (WorldUnit::Cm, "cm"),
                        (WorldUnit::Dm, "dm"),
                        (WorldUnit::M, "m"),
                        (WorldUnit::In, "in"),
                        (WorldUnit::Ft, "ft"),
                    ],
                );
                camera.set_world_unit(unit);
            }
        }
        changed
    }

    /// Draws the quality choice: Fast (sampled gather) or Accurate (exact source-pixel integration).
    ///
    /// Returns true if any setting changed.
    fn quality_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        section(ui, "Quality");
        let mut quality = self.settings.render.quality();
        changed |= choose(
            ui,
            "quality",
            &mut quality,
            &[
                (Quality::Unified, "Unified"),
                (Quality::Accurate, "Accurate"),
            ],
        );
        self.settings.render.set_quality(quality);
        changed
    }

    /// Draws the focal plane, protect, size and maximum radius controls.
    ///
    /// Returns true if any setting changed.
    fn coc_controls(&mut self, ui: &mut egui::Ui, mode: DefocusMode) -> bool {
        let mut changed = false;
        let defocus = &mut self.settings.defocus;
        section(ui, "Circle of confusion");
        if mode == DefocusMode::Depth {
            let direct = defocus.use_direct_math;
            ui.add_enabled_ui(!direct, |ui| {
                changed |= ui
                    .add(
                        egui::Slider::new(
                            &mut defocus.circle_of_confusion.focal_plane,
                            0.0..=100.0,
                        )
                        .clamping(egui::SliderClamping::Never)
                        .text("focal plane"),
                    )
                    .changed();
                ui.small("Focus point: drag the dot in the image");
                changed |= slider(
                    ui,
                    &mut defocus.circle_of_confusion.protect,
                    0.0..=10.0,
                    "protect",
                );
            });
        }
        ui.add_enabled_ui(
            mode == DefocusMode::Twod
                || (defocus.circle_of_confusion.camera_data.is_none() && !defocus.use_direct_math),
            |ui| {
                changed |= slider(
                    ui,
                    &mut defocus.circle_of_confusion.size,
                    0.0..=100.0,
                    "size (radius px)",
                );
            },
        );
        if mode == DefocusMode::Depth {
            let maximum = if defocus.circle_of_confusion.camera_data.is_some() {
                &mut defocus.camera_max_size
            } else {
                &mut defocus.circle_of_confusion.max_size
            };
            changed |= slider(ui, maximum, 1.0..=200.0, "maximum radius");
        }
        changed
    }

    /// Draws the physical camera switch and its lens and filmback controls in depth mode.
    ///
    /// Returns true if any setting changed.
    fn camera_controls(&mut self, ui: &mut egui::Ui, mode: DefocusMode) -> bool {
        let mut changed = false;
        let defocus = &mut self.settings.defocus;
        if mode == DefocusMode::Depth {
            section(ui, "Camera");
            ui.add_enabled_ui(!defocus.use_direct_math, |ui| {
                let mut camera = defocus.circle_of_confusion.camera_data.is_some();
                if ui.checkbox(&mut camera, "Physical camera").changed() {
                    defocus.circle_of_confusion.camera_data = if camera {
                        Some(CameraData::default())
                    } else {
                        None
                    };
                    changed = true;
                }
                if let Some(camera) = &mut defocus.circle_of_confusion.camera_data {
                    changed |= slider(
                        ui,
                        &mut camera.focal_length,
                        1.0..=300.0,
                        "focal length (mm)",
                    );
                    changed |= slider(ui, &mut camera.f_stop, 0.1..=32.0, "f-stop");
                    changed |= slider(
                        ui,
                        &mut camera.filmback.width,
                        1.0..=70.0,
                        "filmback width (mm)",
                    );
                    changed |= slider(
                        ui,
                        &mut camera.filmback.height,
                        1.0..=70.0,
                        "filmback height (mm)",
                    );
                }
            });
        }
        changed
    }

    /// Draws the bokeh tab: filter type, generated bokeh shape and noise, and aspect ratio.
    ///
    /// Returns true if any setting changed.
    fn bokeh_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        changed |= ui
            .checkbox(&mut self.settings.render.filter.preview, "Preview filter")
            .changed();
        section(ui, "Filter");
        let mode = self.settings.render.filter.mode();
        let mut filter = (
            mode,
            if mode == FilterMode::BokehCreator {
                self.settings.bokeh.filter_type()
            } else {
                FilterType::Disc
            },
        );
        let filters = [
            ((FilterMode::Simple, FilterType::Disc), "Simple"),
            ((FilterMode::BokehCreator, FilterType::Disc), "Disc"),
            ((FilterMode::BokehCreator, FilterType::Blade), "Bladed"),
            ((FilterMode::Image, FilterType::Disc), "Image"),
        ];
        changed |= choose(ui, "filter type", &mut filter, &filters);
        self.settings.render.filter.set_mode(filter.0);
        if filter.0 == FilterMode::BokehCreator {
            self.settings.bokeh.set_filter_type(filter.1);
        }
        if filter.0 == FilterMode::Image {
            ui.small("Crop the filter to its bokeh bounds for accurate sampling.");
        }
        let shape = self.settings.bokeh.filter_type();
        let generated = filter.0 == FilterMode::BokehCreator;
        if filter.0 == FilterMode::Simple {
            ui.small("Select Disc or Bladed to edit the bokeh shape.");
        }
        let bokeh = &mut self.settings.bokeh;
        ui.add_enabled_ui(generated, |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut self.settings.render.filter.resolution)
                        .range(1..=u32::MAX)
                        .prefix("resolution "),
                )
                .changed();
            section(ui, "Shape");
            changed |= slider(ui, &mut bokeh.ring_color, 0.0..=1.0, "ring color");
            changed |= slider(ui, &mut bokeh.inner_color, 0.001..=1.0, "inner color");
            for (value, label) in [
                (&mut bokeh.ring_size, "ring size"),
                (&mut bokeh.outer_blur, "outer blur"),
                (&mut bokeh.inner_blur, "inner blur"),
            ] {
                changed |= slider_unclamped(ui, value, 0.0..=1.0, label);
            }
            ui.add_enabled_ui(shape == FilterType::Blade, |ui| {
                changed |= ui
                    .add(egui::Slider::new(&mut bokeh.blades, 3..=16).text("blades"))
                    .changed();
                changed |= slider_unclamped(ui, &mut bokeh.angle, -180.0..=180.0, "angle");
                changed |= slider_unclamped(ui, &mut bokeh.curvature, 0.0..=1.0, "curvature");
            });
            section(ui, "Noise");
            changed |= slider_unclamped(ui, &mut bokeh.noise.size, 0.0..=1.0, "noise size");
            changed |=
                slider_unclamped(ui, &mut bokeh.noise.intensity, 0.0..=1.0, "noise intensity");
            changed |= ui
                .add(egui::DragValue::new(&mut bokeh.noise.seed).prefix("noise seed "))
                .changed();
            section(ui, "Onion rings");
            changed |= ui
                .add(egui::Slider::new(&mut bokeh.rings.count, 1..=50).text("rings"))
                .changed();
            changed |= slider(ui, &mut bokeh.rings.intensity, 0.0..=1.0, "rings intensity");
        });
        section(ui, "Aspect");
        ui.add_enabled_ui(filter.0 != FilterMode::Image, |ui| {
            changed |= slider(ui, &mut bokeh.aspect_ratio, 0.0..=2.0, "aspect ratio");
        });

        changed
    }

    /// Draws the post tab: water drops, wet lens, lateral chromatic aberration, diffusion and bloom.
    ///
    /// Returns true if any setting changed.
    fn post_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let post = &mut self.settings.post;
        section(ui, "Water drops");
        let water = &mut post.water_drops;
        changed |= ui
            .checkbox(&mut water.enable, "Enable water drops")
            .changed();
        ui.add_enabled_ui(water.enable, |ui| {
            changed |= slider(ui, &mut water.amount, 0.0..=1.0, "drop amount");
            changed |= slider(ui, &mut water.size, 0.0..=0.05, "drop size");
            changed |= slider(ui, &mut water.fine_drops, 0.0..=1.0, "fine drops");
            changed |= slider(ui, &mut water.irregularity, 0.0..=1.0, "irregularity");
            changed |= slider(ui, &mut water.running, 0.0..=1.0, "running drops");
            changed |= slider(ui, &mut water.speed, 0.0..=5.0, "drop speed");
            changed |= slider(ui, &mut water.angle, -90.0..=90.0, "drop direction");
            changed |= ui
                .add(egui::DragValue::new(&mut water.frame).prefix("drop frame "))
                .changed();
            changed |= slider(ui, &mut water.refraction, 0.0..=1.0, "refraction");
            changed |= slider(ui, &mut water.dispersion, 0.0..=0.25, "color fringes");
            changed |= slider(ui, &mut water.edges, 0.0..=1.0, "dark edges");
            changed |= slider(ui, &mut water.blur, 0.0..=100.0, "drop blur");
            changed |= slider(ui, &mut water.brightness, 0.0..=50.0, "drop brightness");
            changed |= ui
                .add(egui::DragValue::new(&mut water.seed).prefix("drop seed "))
                .changed();
        });
        section(ui, "Wet lens");
        let wet = &mut post.wet_lens;
        changed |= ui.checkbox(&mut wet.enable, "Enable wet lens").changed();
        ui.add_enabled_ui(wet.enable, |ui| {
            changed |= slider(ui, &mut wet.threshold, 0.0..=50.0, "light threshold");
            changed |= slider(ui, &mut wet.flares, 0.0..=2.0, "flares");
            changed |= slider(ui, &mut wet.flare_size, 0.0..=1.0, "flare size");
            changed |= slider(ui, &mut wet.variation, 0.0..=4.0, "flare variation");
            changed |= slider(ui, &mut wet.detail, 0.0..=1.0, "flare detail");
            changed |= slider(ui, &mut wet.amount, 0.0..=1.0, "water amount");
            changed |= slider(ui, &mut wet.planes, 0.0..=2.0, "planes");
            changed |= ui
                .add(egui::Slider::new(&mut wet.plane_count, 0..=8).text("plane count"))
                .changed();
            changed |= slider(ui, &mut wet.plane_size, 0.0..=0.6, "plane size");
            changed |= slider(ui, &mut wet.streaks, 0.0..=1.0, "streaks");
            changed |= slider(ui, &mut wet.drops, 0.0..=1.0, "soft drops");
            changed |= slider(ui, &mut wet.drop_size, 0.0..=0.1, "soft drop size");
            changed |= slider(ui, &mut wet.speed, 0.0..=5.0, "water speed");
            changed |= ui
                .add(egui::DragValue::new(&mut wet.frame).prefix("water frame "))
                .changed();
            changed |= ui
                .add(egui::DragValue::new(&mut wet.seed).prefix("water seed "))
                .changed();
        });
        section(ui, "Lateral chromatic aberration");
        changed |= ui
            .checkbox(
                &mut post.lateral_chromatic_aberration.enable,
                "Enable lateral chromatic aberration",
            )
            .changed();
        ui.add_enabled_ui(post.lateral_chromatic_aberration.enable, |ui| {
            changed |= slider(
                ui,
                &mut post.lateral_chromatic_aberration.amount,
                -0.05..=0.05,
                "aberration amount",
            );
            changed |= slider(
                ui,
                &mut post.lateral_chromatic_aberration.gamma,
                0.2..=4.0,
                "aberration gamma",
            );
        });
        section(ui, "Diffusion");
        changed |= ui
            .checkbox(&mut post.diffusion.enable, "Enable diffusion")
            .changed();
        ui.add_enabled_ui(post.diffusion.enable, |ui| {
            changed |= slider(
                ui,
                &mut post.diffusion.amount,
                0.0..=1.0,
                "diffusion amount",
            );
            changed |= slider(ui, &mut post.diffusion.size, 0.0..=0.2, "diffusion size");
        });
        section(ui, "Bloom");
        changed |= ui
            .checkbox(&mut post.bloom.enable, "Enable bloom")
            .changed();
        ui.add_enabled_ui(post.bloom.enable, |ui| {
            changed |= slider(ui, &mut post.bloom.amount, 0.0..=1.0, "bloom amount");
            changed |= slider(ui, &mut post.bloom.size, 0.0..=0.2, "bloom size");
            changed |= slider_unclamped(ui, &mut post.bloom.threshold, 0.0..=10.0, "threshold");
        });
        changed
    }

    /// Draws the non-uniform tab: catseye, barndoors, astigmatism, axial aberration, and center.
    ///
    /// Returns true if any setting changed.
    fn non_uniform_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let non_uniform = &mut self.settings.non_uniform;
        let catseye = &mut non_uniform.catseye;
        section(ui, "Catseye");
        changed |= ui.checkbox(&mut catseye.enable, "Enable catseye").changed();
        ui.add_enabled_ui(catseye.enable, |ui| {
            changed |= slider(ui, &mut catseye.amount, -2.0..=2.0, "catseye amount");
            changed |= ui
                .checkbox(&mut catseye.inverse, "Inverse catseye")
                .changed();
            changed |= ui
                .checkbox(
                    &mut catseye.inverse_foreground,
                    "Inverse catseye in foreground",
                )
                .changed();
            changed |= slider(ui, &mut catseye.gamma, 0.2..=4.0, "catseye gamma");
            changed |= slider(ui, &mut catseye.softness, 0.01..=1.0, "softness");
            changed |= ui
                .checkbox(
                    &mut catseye.relative_to_screen,
                    "Relative to screen dimensions",
                )
                .changed();
        });
        section(ui, "Barndoors");
        let barndoors = &mut non_uniform.barndoors;
        changed |= ui
            .checkbox(&mut barndoors.enable, "Enable barndoors")
            .changed();
        ui.add_enabled_ui(barndoors.enable, |ui| {
            changed |= slider(ui, &mut barndoors.amount, -1.0..=1.0, "barndoors amount");
            changed |= ui
                .checkbox(&mut barndoors.inverse, "Inverse barndoors")
                .changed();
            changed |= ui
                .checkbox(
                    &mut barndoors.inverse_foreground,
                    "Inverse barndoors in foreground",
                )
                .changed();
            changed |= slider(ui, &mut barndoors.gamma, 0.2..=4.0, "barndoors gamma");
            changed |= slider(ui, &mut barndoors.top, 0.0..=100.0, "top");
            changed |= slider(ui, &mut barndoors.bottom, 0.0..=100.0, "bottom");
            changed |= slider(ui, &mut barndoors.left, 0.0..=100.0, "left");
            changed |= slider(ui, &mut barndoors.right, 0.0..=100.0, "right");
        });
        section(ui, "Astigmatism");
        let astigmatism = &mut non_uniform.astigmatism;
        changed |= ui
            .checkbox(&mut astigmatism.enable, "Enable astigmatism")
            .changed();
        ui.add_enabled_ui(astigmatism.enable, |ui| {
            changed |= slider(
                ui,
                &mut astigmatism.amount,
                -2.0..=2.0,
                "astigmatism amount",
            );
            changed |= slider(ui, &mut astigmatism.gamma, 0.2..=4.0, "astigmatism gamma");
        });
        section(ui, "Axial aberration");
        let axial = &mut non_uniform.axial_aberration;
        changed |= ui
            .checkbox(&mut axial.enable, "Enable axial aberration")
            .changed();
        ui.add_enabled_ui(axial.enable, |ui| {
            changed |= slider(ui, &mut axial.amount, -1.0..=1.0, "axial amount");
            let mut color = axial.color_type();
            changed |= choose(
                ui,
                "colors",
                &mut color,
                &[
                    (AxialAberrationType::RedBlue, "Red / blue"),
                    (AxialAberrationType::BlueYellow, "Blue / yellow"),
                    (AxialAberrationType::GreenPurple, "Green / purple"),
                ],
            );
            axial.set_color_type(color);
        });
        section(ui, "Spherical aberration");
        let spherical = &mut non_uniform.spherical_aberration;
        changed |= ui
            .checkbox(&mut spherical.enable, "Enable spherical aberration")
            .changed();
        ui.add_enabled_ui(spherical.enable, |ui| {
            changed |= slider(ui, &mut spherical.amount, -1.0..=1.0, "spherical amount");
        });
        section(ui, "Coma");
        let coma = &mut non_uniform.coma;
        changed |= ui.checkbox(&mut coma.enable, "Enable coma").changed();
        ui.add_enabled_ui(coma.enable, |ui| {
            changed |= slider(ui, &mut coma.amount, -1.0..=1.0, "coma amount");
        });
        section(ui, "Shimmer");
        let shimmer = &mut non_uniform.shimmer;
        changed |= ui.checkbox(&mut shimmer.enable, "Enable shimmer").changed();
        ui.add_enabled_ui(shimmer.enable, |ui| {
            changed |= slider(ui, &mut shimmer.amount, 0.0..=1.0, "shimmer amount");
            changed |= slider(ui, &mut shimmer.color, 0.0..=1.0, "shimmer color");
            changed |= slider(ui, &mut shimmer.softness, 0.0..=1.0, "shimmer softness");
            changed |= slider(ui, &mut shimmer.scale, 0.1..=2.0, "shimmer scale");
            changed |= slider(ui, &mut shimmer.angle, -90.0..=90.0, "shimmer angle");
            changed |= ui
                .add(egui::DragValue::new(&mut shimmer.seed).prefix("shimmer seed "))
                .changed();
        });
        section(ui, "Field curvature");
        let curvature = &mut non_uniform.field_curvature;
        changed |= ui
            .checkbox(&mut curvature.enable, "Enable field curvature")
            .changed();
        ui.add_enabled_ui(curvature.enable, |ui| {
            changed |= slider(ui, &mut curvature.amount, -50.0..=50.0, "curvature amount");
        });
        section(ui, "Focus tilt");
        let tilt = &mut non_uniform.focus_tilt;
        changed |= ui.checkbox(&mut tilt.enable, "Enable focus tilt").changed();
        ui.add_enabled_ui(tilt.enable, |ui| {
            changed |= slider(ui, &mut tilt.amount, -100.0..=100.0, "tilt amount");
            changed |= slider(ui, &mut tilt.angle, -180.0..=180.0, "tilt angle");
        });
        section(ui, "Bokeh");
        changed |= ui
            .checkbox(
                &mut non_uniform.inverse_foreground,
                "Inverse bokeh in foreground",
            )
            .changed();
        changed |= ui
            .checkbox(&mut non_uniform.eclipsed_bokeh, "Eclipsed bokeh")
            .changed();
        if let Some(image) = &self.original {
            section(ui, "Center");
            changed |= slider(
                ui,
                &mut self.settings.render.center.x,
                0.0..=image.resolution_vec2().x,
                "center X (px)",
            );
            changed |= slider(
                ui,
                &mut self.settings.render.center.y,
                0.0..=image.resolution_vec2().y,
                "center Y (px)",
            );
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// Checks that every bokeh control is drawn, in legacy order, in each filter mode.
    #[test]
    fn all_bokeh_knobs_stay_visible_in_legacy_knob_order_in_every_mode() {
        let (jobs, _input) = mpsc::channel();
        let (_output, results) = mpsc::channel();
        let mut viewer = Viewer::from_channels(jobs, results);
        for (mode, shape) in [
            (FilterMode::Simple, FilterType::Disc),
            (FilterMode::BokehCreator, FilterType::Disc),
            (FilterMode::BokehCreator, FilterType::Blade),
            (FilterMode::Image, FilterType::Disc),
        ] {
            viewer.settings.render.filter.set_mode(mode);
            viewer.settings.bokeh.set_filter_type(shape);
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(500.0, 1500.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        viewer.bokeh_controls(ui);
                    });
                },
            );
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let egui::Shape::Text(text) = &shape.shape {
                        Some(text.galley.job.text.as_str())
                    } else {
                        None
                    }
                })
                .collect();
            output.textures_delta.clear();
            let mut previous = 0;
            for label in [
                "Preview filter",
                "filter type",
                "resolution ",
                "ring color",
                "inner color",
                "ring size",
                "outer blur",
                "inner blur",
                "blades",
                "angle",
                "curvature",
                "noise size",
                "noise intensity",
                "noise seed ",
                "aspect ratio",
            ] {
                let index = labels
                    .iter()
                    .position(|text| text.starts_with(label))
                    .unwrap_or_else(|| panic!("Missing {label} in {mode:?}: {labels:?}"));
                assert!(index >= previous, "{label} is out of legacy knob order");
                previous = index;
            }
        }
    }
}
