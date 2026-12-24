//! Repository-wide constants shared by the release and licensing tasks.
/// GitHub `owner/name` slug of the project, used to build release API URLs.
pub const REPOSITORY: &str = "opendefocus/opendefocus";
/// Icons in the OpenFX bundle, one for each plugin. Hosts look for `<plugin identifier>.png` in `Resources`.
pub const PLUGIN_ICONS: [&str; 2] = [
    "org.opendefocus.OpenDefocus.png",
    "org.opendefocus.OpenDefocusLayered.png",
];
