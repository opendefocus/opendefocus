//! Builds [`Settings`] from the defaults and a JSON overlay that names only the fields to change.

use super::Settings;
use super::circle_of_confusion::CameraData;
use crate::error::{Error, Result};
use serde_json::Value;

/// Path of the camera data, which is `null` by default; an overlay that sets fields in it starts
/// from the camera defaults.
const CAMERA_DATA_PATH: &str = "settings.defocus.circle_of_confusion.camera_data";

impl Settings {
    /// Returns the default settings with the JSON object `patch` merged into them, recursively.
    ///
    /// The serialized defaults serve as the schema, so a key that the settings do not have is an
    /// error. That also catches misspellings in nested settings.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownSetting`] for a key the settings do not have,
    /// [`Error::SettingNotObject`] when `patch` or one of its values is merged into a non-object,
    /// and [`Error::InvalidSettings`] when the merged settings do not deserialize.
    pub fn from_overlay(patch: Value) -> Result<Self> {
        let mut value = serde_json::to_value(Self::default())?;
        if !patch.is_object() {
            return Err(Error::SettingNotObject("settings".into()));
        }
        overlay(&mut value, patch, "settings")?;
        Ok(serde_json::from_value(value)?)
    }
}

/// Merges `patch` into `base`, recursively; `path` names `base` in error messages.
///
/// # Errors
///
/// Returns [`Error::UnknownSetting`] for a key `base` does not have and
/// [`Error::SettingNotObject`] when an object is merged into a non-object.
fn overlay(base: &mut Value, patch: Value, path: &str) -> Result<()> {
    let Value::Object(fields) = patch else {
        *base = patch;
        return Ok(());
    };
    if base.is_null() && path == CAMERA_DATA_PATH {
        *base = serde_json::to_value(CameraData::default())?;
    }
    let object = base
        .as_object_mut()
        .ok_or_else(|| Error::SettingNotObject(path.into()))?;
    for (key, value) in fields {
        let child_path = format!("{path}.{key}");
        let child = object
            .get_mut(&key)
            .ok_or_else(|| Error::UnknownSetting(child_path.clone()))?;
        overlay(child, value, &child_path)?;
    }
    Ok(())
}

/// Tests for merging overlays into the default settings.
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An overlay changes only the fields it names.
    #[test]
    fn overlay_changes_only_named_fields() {
        let settings = Settings::from_overlay(json!({
            "defocus": {"circle_of_confusion": {"size": 12.5}}
        }))
        .unwrap();
        let mut expected = Settings::default();
        expected.defocus.circle_of_confusion.size = 12.5;
        assert_eq!(
            serde_json::to_value(settings).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }

    /// Unknown keys, non-objects and wrongly typed values are rejected with their path.
    #[test]
    fn overlay_rejects_bad_patches() {
        let unknown = Settings::from_overlay(json!({"defocus": {"radius": 1}})).unwrap_err();
        assert!(
            matches!(unknown, Error::UnknownSetting(path) if path == "settings.defocus.radius")
        );
        assert!(matches!(
            Settings::from_overlay(json!(3)).unwrap_err(),
            Error::SettingNotObject(_)
        ));
        assert!(matches!(
            Settings::from_overlay(json!({"defocus": {"circle_of_confusion": {"size": "big"}}}))
                .unwrap_err(),
            Error::InvalidSettings(_)
        ));
    }

    /// Setting a camera field starts from the camera defaults instead of failing on `null`.
    #[test]
    fn overlay_fills_camera_defaults() {
        let settings = Settings::from_overlay(json!({
            "defocus": {"circle_of_confusion": {"camera_data": {"f_stop": 2.0}}}
        }))
        .unwrap();
        let camera = settings.defocus.circle_of_confusion.camera_data.unwrap();
        assert_eq!(camera.f_stop, 2.0);
        assert_eq!(camera.focal_length, CameraData::default().focal_length);
    }
}
