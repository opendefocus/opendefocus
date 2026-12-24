//! Hardware tests of Gamma of the catseye and the astigmatism, which changes how fast they grow towards the edge and not
//! where they point.
use super::catseye_range_tests::{FRAME, LIGHT, RADIUS, difference, disc, settings};
use crate::datamodel::{Settings, render::Quality};

/// Both qualities.
const QUALITIES: [Quality; 2] = [Quality::Unified, Quality::Accurate];
/// Largest share of the light of a disc that may lie elsewhere than expected. Every pixel weighs the light against its
/// neighbours, whose strength changes a little differently.
const TOLERANCE: f32 = 1.0e-2;
/// Amount of the effects.
const AMOUNT: f32 = 0.5;

/// Returns settings at `quality` with one of the effects at `amount` and `gamma`.
fn effect(quality: Quality, astigmatism: bool, amount: f32, gamma: f32) -> Settings {
    let mut settings = settings(quality, amount, 0.0, 0.0);
    let lens = &mut settings.non_uniform;
    lens.catseye.enable = !astigmatism;
    lens.catseye.gamma = gamma;
    lens.astigmatism.enable = astigmatism;
    lens.astigmatism.amount = amount;
    lens.astigmatism.gamma = gamma;
    settings
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Away from the axes and the diagonals, a disc at another Gamma is that of a stronger or weaker effect at Gamma 1.
async fn hardware_gamma_keeps_the_direction_of_the_lens_effects() {
    let place = [0, 1].map(|axis| {
        let half = FRAME[axis] as f32 * 0.5;
        (LIGHT[axis] as f32 - half) / half
    });
    let distance = place[0].hypot(place[1]);
    for quality in QUALITIES {
        for astigmatism in [false, true] {
            for gamma in [0.5, 2.0] {
                for depth in [RADIUS, -RADIUS] {
                    let powered = disc(effect(quality, astigmatism, AMOUNT, gamma), depth).await;
                    let amount = AMOUNT * distance.powf(1.0 / gamma - 1.0);
                    let expected = disc(effect(quality, astigmatism, amount, 1.0), depth).await;
                    let plain = disc(effect(quality, astigmatism, AMOUNT, 1.0), depth).await;
                    let error = difference(&powered, &expected);
                    let case = format!("{quality:?}, astigmatism {astigmatism}, gamma {gamma}");
                    assert!(error < TOLERANCE, "{case}: {error}");
                    assert!(
                        difference(&powered, &plain) > error * 2.0,
                        "{case}: no effect"
                    );
                }
            }
        }
    }
}
