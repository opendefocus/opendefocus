//! Page and group layout of the parameter set: the pages, the groups nested under them, and
//! the page order written to the host. The tables here decide where each parameter appears in the UI.

use crate::layers::PluginKind;

use super::{OFX_PLUGIN_PROP_PARAM_PAGE_ORDER, Props, Result, c_int, c_string};

/// A parameter page: the tab a host shows its children on.
#[derive(Clone, Copy)]
pub struct PageDef {
    /// Name in the parameter set. Must differ from every parameter and group name.
    pub name: &'static str,
    /// Tab title shown to the user.
    pub label: &'static str,
}

/// Pages in display order (kOfxPluginPropParamPageOrder). Every leaf parameter is the child of
/// exactly one page, through its group's page (see [`GroupDef::page`]).
pub const PAGES: &[PageDef] = &[
    PageDef {
        name: "pageDefocus",
        label: "Defocus",
    },
    PageDef {
        name: "pageCamera",
        label: "Camera",
    },
    PageDef {
        name: "pageBokeh",
        label: "Bokeh",
    },
    PageDef {
        name: "pageNonUniform",
        label: "Non-Uniform",
    },
    PageDef {
        name: "pagePost",
        label: "Post",
    },
];

/// A group (sub-section) that parameters are placed in.
#[derive(Clone, Copy)]
pub struct GroupDef {
    /// Name in the parameter set, referenced by each parameter's `group`.
    pub name: &'static str,
    /// Section title shown to the user.
    pub label: &'static str,
    /// The page whose layout lists this group's parameters.
    pub page: &'static str,
    /// The group this one is nested in, for sub-sections.
    pub parent: Option<&'static str>,
}

/// Groups in display order. Every parameter's `group` must name one of these. Groups are not
/// page children (OFX allows only non-group parameters there), so a group's page is the page of
/// its parameters.
pub const GROUPS: &[GroupDef] = &[
    GroupDef {
        name: "defocus",
        label: "Defocus",
        page: "pageDefocus",
        parent: None,
    },
    GroupDef {
        name: "highlightBoost",
        label: "Highlight Boost",
        page: "pageDefocus",
        parent: None,
    },
    GroupDef {
        name: "camera",
        label: "Camera",
        page: "pageCamera",
        parent: None,
    },
    GroupDef {
        name: "iris",
        label: "Iris",
        page: "pageCamera",
        parent: None,
    },
    GroupDef {
        name: "bokeh",
        label: "Bokeh",
        page: "pageBokeh",
        parent: None,
    },
    GroupDef {
        name: "nonUniform",
        label: "Non-Uniform",
        page: "pageNonUniform",
        parent: None,
    },
    GroupDef {
        name: "catseye",
        label: "Catseye",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "axialAberration",
        label: "Axial Aberration",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "sphericalAberration",
        label: "Spherical Aberration",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "coma",
        label: "Coma",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "shimmer",
        label: "Shimmer",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "lensDirt",
        label: "Lens Dirt",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "fieldCurvature",
        label: "Field Curvature",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "focusTilt",
        label: "Focus Tilt",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "astigmatism",
        label: "Astigmatism",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "barndoors",
        label: "Barndoors",
        page: "pageNonUniform",
        parent: Some("nonUniform"),
    },
    GroupDef {
        name: "waterDrops",
        label: "Water drops",
        page: "pagePost",
        parent: None,
    },
    GroupDef {
        name: "wetLens",
        label: "Wet lens",
        page: "pagePost",
        parent: None,
    },
    GroupDef {
        name: "lateralChromaticAberration",
        label: "Lateral chromatic aberration",
        page: "pagePost",
        parent: None,
    },
    GroupDef {
        name: "diffusion",
        label: "Diffusion",
        page: "pagePost",
        parent: None,
    },
    GroupDef {
        name: "bloom",
        label: "Bloom",
        page: "pagePost",
        parent: None,
    },
    GroupDef {
        name: "vignetting",
        label: "Vignetting",
        page: "pagePost",
        parent: None,
    },
];

/// The group with the depths of the layers, which only `OpenDefocusLayered` has.
pub const LAYER_GROUP: GroupDef = GroupDef {
    name: "layers",
    label: "Layers",
    page: "pageDefocus",
    parent: None,
};

/// The groups of a plugin, in display order.
pub fn groups(kind: PluginKind) -> impl Iterator<Item = &'static GroupDef> {
    let layers = (kind == PluginKind::Layered).then_some(&LAYER_GROUP);
    GROUPS.iter().chain(layers)
}

/// Returns the page that lists the parameters of `group`, or `None` if no group in [`GROUPS`] has
/// that name.
#[must_use]
pub fn page_of(group: &str) -> Option<&'static str> {
    GROUPS.iter().find(|g| g.name == group).map(|g| g.page)
}

/// Sets kOfxPluginPropParamPageOrder on the effect property set (`DescribeInContext`).
///
/// # Errors
///
/// Returns [`OfxError`] if the host rejects the property.
///
/// # Panics
///
/// Panics if a page name in the static table contains a NUL byte, which it never does.
pub fn set_page_order(props: &Props<'_>) -> Result<()> {
    for (i, page) in PAGES.iter().enumerate() {
        props.set_string(
            OFX_PLUGIN_PROP_PARAM_PAGE_ORDER,
            i as c_int,
            &c_string(page.name)?,
        )?;
    }
    Ok(())
}
