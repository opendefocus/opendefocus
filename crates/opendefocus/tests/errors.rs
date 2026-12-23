//! Checks that a user of the crate can name its error type and match on the cause of a failure.
#![cfg(feature = "wgpu")]

use opendefocus::{Error, datamodel::Settings, validate_adaptive_settings};

#[test]
/// Settings outside the supported range are told apart from other failures by their variant.
fn callers_can_match_on_an_error() {
    let mut settings = Settings::default();
    settings.defocus.circle_of_confusion.size = f32::NAN;
    let result: opendefocus::Result<()> = validate_adaptive_settings(&settings);
    assert!(matches!(result, Err(Error::AdaptiveSettingsUnsupported(_))));
}
