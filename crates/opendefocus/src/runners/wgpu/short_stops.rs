//! Lets a render stop soon after the abort flag was raised: it submits its GPU work in small parts and waits for each,
//! because the GPU finishes what was submitted. Normal renders submit more at once, which takes less time.
use super::{PassRecorder, WgpuRunner};
use crate::error::Result;
use std::sync::{MutexGuard, PoisonError};

impl WgpuRunner {
    /// Returns this runner with its GPU work in small parts. The web cannot wait for them, so there nothing changes.
    pub(crate) fn with_short_stops(&self) -> Self {
        Self {
            short_stops: cfg!(not(target_arch = "wasm32")),
            ..self.clone()
        }
    }

    /// Waits until no other gather with short stops runs a band, and keeps them waiting while the result lives. Two bands
    /// at once took up to ten times as long as each by itself, and a stop waits for both.
    /// Without short stops nothing waits.
    pub(super) fn take_band_turn(&self) -> Option<MutexGuard<'_, ()>> {
        self.short_stops.then(|| {
            self.band_turn
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        })
    }

    /// Ends a stage of a render whose work was submitted: with short stops it waits until the GPU finished it.
    ///
    /// # Errors
    /// Returns the errors of [`Self::wait_for_gpu`].
    pub(super) fn end_stage(&self) -> Result<()> {
        if self.short_stops {
            self.wait_for_gpu()?;
        }
        Ok(())
    }

    /// Ends a stage that `encoder` recorded and returns the recorder of the next one. Without short stops both stages
    /// stay in one submission.
    ///
    /// # Errors
    /// Returns the errors of [`Self::wait_for_gpu`].
    pub(super) fn next_stage<'a>(
        &'a self,
        encoder: PassRecorder<'a>,
        label: &str,
    ) -> Result<PassRecorder<'a>> {
        if !self.short_stops {
            return Ok(encoder);
        }
        encoder.submit();
        self.wait_for_gpu()?;
        Ok(self.recorder(label))
    }
}

/// Hardware tests of short stops.
#[cfg(test)]
mod tests {
    use crate::{
        OpenDefocusRenderer,
        datamodel::{
            Settings, UVector2,
            defocus::DefocusMode,
            render::{FilterMode, Quality},
        },
        error::Error,
    };
    use ndarray::{Array2, Array3};
    use std::time::Duration;

    /// Height and width of the test picture.
    const SIZE: (usize, usize) = (540, 960);

    /// Renders bright dots over a gradient, in front of and behind the focus.
    async fn render(
        renderer: &OpenDefocusRenderer,
        settings: &Settings,
    ) -> crate::error::Result<Array3<f32>> {
        let (height, width) = SIZE;
        let mut image = Array3::from_shape_fn((height, width, 4), |(y, x, channel)| {
            let dot = if y % 61 < 2 && x % 83 < 2 { 40.0 } else { 0.0 };
            let shade = (y * (channel + 1) + x) as f32 / 4000.0;
            if channel == 3 { 1.0 } else { shade + dot }
        });
        let depth = Array2::from_shape_fn(SIZE, |(y, x)| {
            if (y / 90 + x / 160) % 2 == 0 {
                0.5
            } else {
                1.0 + x as f32 / 100.0
            }
        });
        renderer
            .render(settings.clone(), image.view_mut(), Some(depth), None)
            .await?;
        Ok(image)
    }

    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    /// Renders with short stops equal normal ones, before and after some that were stopped halfway.
    async fn hardware_short_stops_do_not_change_the_picture() {
        let mut settings = Settings::default();
        settings.render.resolution = UVector2 {
            x: SIZE.1 as u32,
            y: SIZE.0 as u32,
        };
        settings.defocus.set_defocus_mode(DefocusMode::Depth);
        settings.defocus.circle_of_confusion.size = 30.0;
        settings.defocus.circle_of_confusion.max_size = 30.0;
        settings.defocus.circle_of_confusion.focal_plane = 1.0;
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        let stopping = renderer.with_short_stops();
        for (quality, filter) in [
            (Quality::Unified, FilterMode::Simple),
            (Quality::Unified, FilterMode::BokehCreator),
            (Quality::Accurate, FilterMode::Simple),
        ] {
            settings.render.set_quality(quality);
            settings.render.filter.set_mode(filter);
            let normal = render(&renderer, &settings).await.unwrap();
            assert!(
                render(&stopping, &settings).await.unwrap() == normal,
                "{quality:?} {filter:?}"
            );
            let mut stopped = 0;
            for step in 1..12 {
                let raise = std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(4 * step));
                    crate::abort::set_aborted(true);
                });
                let result = render(&stopping, &settings).await;
                raise.join().unwrap();
                crate::abort::set_aborted(false);
                match result {
                    Err(Error::AdaptiveCancelled) => stopped += 1,
                    // Not compared by the macro, which would print both pictures.
                    result => assert!(result.is_ok_and(|picture| picture == normal), "stop {step}"),
                }
                assert!(
                    render(&stopping, &settings).await.unwrap() == normal,
                    "after stop {step}"
                );
            }
            assert!(stopped > 0, "{quality:?} {filter:?}: nothing was stopped");
        }
    }
}
