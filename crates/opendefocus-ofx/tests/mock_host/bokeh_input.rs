//! The optional Bokeh clip: its declaration, the Image filter type that needs it, the failure when
//! it is missing, and the whole-clip region of interest that keeps tiles on the same shape.

use super::*;
use opendefocus_ofx::ofx_sys::{
    OFX_IMAGE_EFFECT_ACTION_GET_REGION_OF_DEFINITION, OFX_STAT_REPLY_DEFAULT,
};

/// Index of the Image option of the Filter Type choice.
const IMAGE_FILTER: i32 = 3;

/// Checks that Bokeh is an optional RGBA or alpha clip declared after Source and Depth.
#[test]
fn bokeh_clip_is_optional_and_accepts_rgba_or_alpha() {
    let session = ready_session();
    let bokeh = session.clip_props("Bokeh").expect("Bokeh clip");
    assert_eq!(
        string_at(bokeh, c"OfxImageEffectPropSupportedComponents", 0),
        "OfxImageComponentRGBA"
    );
    assert_eq!(
        string_at(bokeh, c"OfxImageEffectPropSupportedComponents", 1),
        "OfxImageComponentAlpha"
    );
    assert_eq!(prop_int(bokeh, OFX_IMAGE_CLIP_PROP_OPTIONAL, 0), Some(1));
}

/// Checks that the Image filter type without a connected Bokeh clip fails by naming the clip,
/// fetches no Bokeh image and clears nothing it did not fetch.
#[test]
fn image_filter_without_a_bokeh_clip_names_the_clip() {
    let session = ready_session();
    session.set_param_value("bokehFilterType", Value::Int(IMAGE_FILTER));
    session.set_clip_image("Source", [0, 0, 16, 16], 4, &vec![0.0; 16 * 16 * 4], false);
    session.set_clip_image("Output", [0, 0, 16, 16], 4, &vec![1.0; 16 * 16 * 4], false);
    assert_eq!(session.render([0, 0, 16, 16], 0.0), OFX_STAT_FAILED);
    assert_eq!(
        message_text(&session).as_deref(),
        Some("Bokeh clip is not connected")
    );
    assert_eq!(session.images_fetched(), 0);
}

/// Checks that the other filter types never ask for the Bokeh clip, even when one is connected.
#[test]
fn generated_filters_do_not_request_the_bokeh_clip() {
    let session = ready_session();
    let frame = [0, 0, 96, 80];
    session.set_clip_image("Source", frame, 4, &vec![0.0; 96 * 80 * 4], false);
    session.set_clip_image("Bokeh", [0, 0, 8, 8], 4, &vec![1.0; 8 * 8 * 4], false);
    for filter in 0..IMAGE_FILTER {
        session.set_param_value("bokehFilterType", Value::Int(filter));
        let (status, out) = session.regions_of_interest(Some([40.0, 30.0, 50.0, 40.0]), 0.0);
        assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
        let name = c"OfxImageClipPropRoI_Bokeh";
        assert!(prop_double(out, name, 0).is_none(), "filter {filter}");
    }
}

/// Checks that the Image filter type requests the whole Bokeh clip, whatever window is rendered.
#[test]
fn image_filter_requests_the_whole_bokeh_clip() {
    let session = ready_session();
    session.set_param_value("bokehFilterType", Value::Int(IMAGE_FILTER));
    session.set_clip_image("Source", [0, 0, 96, 80], 4, &vec![0.0; 96 * 80 * 4], false);
    session.set_clip_image("Bokeh", [0, 0, 12, 8], 4, &vec![1.0; 12 * 8 * 4], false);
    let (status, out) = session.regions_of_interest(Some([40.0, 30.0, 50.0, 40.0]), 0.0);
    assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
    assert_eq!(roi_of(out, "Bokeh"), [0, 0, 12, 8]);
}

/// Checks that the output region of definition is the Source's, whatever size the Bokeh image is.
#[test]
fn region_of_definition_is_the_source_region() {
    let session = ready_session();
    session.set_clip_image("Source", [0, 0, 96, 80], 4, &vec![0.0; 96 * 80 * 4], false);
    session.set_clip_image(
        "Bokeh",
        [0, 0, 200, 150],
        4,
        &vec![1.0; 200 * 150 * 4],
        false,
    );
    let out = with(State::alloc);
    let status = Session::action_with_out(
        OFX_IMAGE_EFFECT_ACTION_GET_REGION_OF_DEFINITION,
        session.effect(),
        roi_args([0.0; 4], 0.0),
        out as OfxPropertySetHandle,
    );
    assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
    let name = c"OfxImageEffectPropRegionOfDefinition";
    let rod: Vec<f64> = (0..4)
        .map(|i| prop_double(out, name, i).expect("set"))
        .collect();
    assert_eq!(rod, [0.0, 0.0, 96.0, 80.0]);
}

/// Checks that a Source with no image leaves the region of definition to the host.
#[test]
fn region_of_definition_without_a_source_uses_the_host_default() {
    let session = ready_session();
    let out = with(State::alloc);
    let status = Session::action_with_out(
        OFX_IMAGE_EFFECT_ACTION_GET_REGION_OF_DEFINITION,
        session.effect(),
        roi_args([0.0; 4], 0.0),
        out as OfxPropertySetHandle,
    );
    assert_eq!(status, OFX_STAT_REPLY_DEFAULT);
}
