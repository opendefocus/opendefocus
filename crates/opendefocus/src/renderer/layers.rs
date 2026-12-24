//! Renders several picture layers as one shot.
use crate::OpenDefocusRenderer;
use crate::datamodel::{Settings, render::RenderSpecs};
#[cfg(not(feature = "wgpu"))]
use crate::error::Error;
use crate::error::Result;
use crate::layer::Layer;
use ndarray::Array3;

impl OpenDefocusRenderer {
    /// Renders `layers`, listed from back to front, as one shot and returns the picture.
    ///
    /// The list decides what lies in front; the depth of a layer decides only its blur. What a layer hides comes from
    /// the layers behind it, and a blurred layer cuts its shape into the lights behind it, as a real lens shows it.
    /// Bloom, water drops, vignetting and the other effects of the whole picture act on the finished picture.
    ///
    /// Every layer covers `render_specs.full_region`; see [`render_stripe`](Self::render_stripe) for the regions and
    /// the source context that they need. Only `render_specs.render_region` of the returned picture is rendered. One
    /// layer renders as [`render_stripe`](Self::render_stripe) does.
    ///
    /// `settings.non_uniform.eclipsed_bokeh` lets the foreground within a layer cut the lights of the same layer. It
    /// acts on the frontmost layer only: the lights of the others are cut by the layers in front of them.
    ///
    /// # Errors
    /// Returns `InvalidDimensions` when the layers are not one to [`MAX_LAYERS`](crate::MAX_LAYERS) RGBA images with
    /// depth maps of one size, and an error when the settings are invalid or rendering fails. Without the `wgpu`
    /// feature, returns [`Error::AdaptiveWgpuRequired`](crate::Error::AdaptiveWgpuRequired).
    pub async fn render_layers(
        &self,
        render_specs: RenderSpecs,
        settings: Settings,
        layers: Vec<Layer>,
        filter: Option<Array3<f32>>,
    ) -> Result<Array3<f32>> {
        let flat = crate::layer::flatten(&layers)?;
        Self::validate(&settings, flat.depth.as_ref(), filter.as_ref())?;
        #[cfg(feature = "wgpu")]
        {
            crate::worker::adaptive_render::render_layers(
                &self.runner,
                &render_specs,
                &settings,
                flat,
                layers,
                filter,
            )
            .await
        }
        #[cfg(not(feature = "wgpu"))]
        {
            let _ = (render_specs, flat);
            Err(Error::AdaptiveWgpuRequired)
        }
    }
}
