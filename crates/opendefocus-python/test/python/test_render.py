"""Tests that render small images through the native renderer on the available GPU."""

from typing import Any, cast

import numpy as np
import opendefocus
import pytest

SIZE = 64
RADIUS = 6.0


@pytest.fixture(scope="module")
def renderer() -> opendefocus.Renderer:
    return opendefocus.Renderer()


def _point_image() -> np.ndarray:
    image = np.zeros((SIZE, SIZE, 4), dtype=np.float32)
    image[SIZE // 2, SIZE // 2] = 1.0
    return image


def _radius_settings() -> dict:
    return {"defocus": {"circle_of_confusion": {"size": RADIUS}}}


def test_device_is_named(renderer: opendefocus.Renderer) -> None:
    assert renderer.device


def test_default_settings_are_nested_dicts() -> None:
    settings = opendefocus.default_settings()
    assert isinstance(settings["defocus"]["circle_of_confusion"]["size"], float)


def test_render_spreads_a_point_keeping_energy(renderer: opendefocus.Renderer) -> None:
    image = _point_image()
    result = renderer.render(image, settings=_radius_settings())
    assert result.shape == image.shape
    assert result.dtype == np.float32
    centre = SIZE // 2
    assert result[centre, centre, 0] < 0.1
    assert result[centre, centre + int(RADIUS) // 2, 0] > 0.0
    assert result[centre, centre + int(RADIUS) * 2, 0] == 0.0
    assert np.isclose(result[..., 3].sum(), 1.0, rtol=0.01)
    assert image[centre, centre, 0] == 1.0, "the input must not change"


def test_render_takes_depth(renderer: opendefocus.Renderer) -> None:
    depth = np.full((SIZE, SIZE), 0.5, dtype=np.float32)
    result = renderer.render(_point_image(), depth=depth, settings=_radius_settings())
    assert result.shape == (SIZE, SIZE, 4)
    assert np.isfinite(result).all()


def test_render_takes_a_bokeh_image(renderer: opendefocus.Renderer) -> None:
    bokeh = np.ones((16, 16, 4), dtype=np.float32)
    result = renderer.render(_point_image(), bokeh=bokeh, settings=_radius_settings())
    assert np.isclose(result[..., 3].sum(), 1.0, rtol=0.01)


def test_render_accepts_non_contiguous_input(renderer: opendefocus.Renderer) -> None:
    image = np.asfortranarray(_point_image())
    result = renderer.render(image, settings=_radius_settings())
    expected = renderer.render(_point_image(), settings=_radius_settings())
    assert np.array_equal(result, expected)


def test_render_takes_typed_settings(renderer: opendefocus.Renderer) -> None:
    settings = opendefocus.Settings()
    settings.defocus.circle_of_confusion.size = RADIUS
    result = renderer.render(_point_image(), settings=settings)
    expected = renderer.render(_point_image(), settings=_radius_settings())
    assert np.array_equal(result, expected)


def test_lens_effects_are_centred_on_the_image(renderer: opendefocus.Renderer) -> None:
    image = np.zeros((SIZE, SIZE, 4), dtype=np.float32)
    image[SIZE // 2, 8] = 1.0
    image[SIZE // 2, SIZE - 1 - 8] = 1.0
    settings = opendefocus.Settings()
    settings.defocus.circle_of_confusion.size = RADIUS
    settings.non_uniform.catseye.enable = True
    settings.non_uniform.catseye.amount = 1.0
    alpha = renderer.render(image, settings=settings)[..., 3]
    assert np.max(alpha) < 0.1, "both points must be blurred"
    assert np.allclose(alpha, alpha[:, ::-1], atol=0.005), "bokeh not mirrored"


def test_unknown_setting_is_an_error(renderer: opendefocus.Renderer) -> None:
    with pytest.raises(
        opendefocus.Error,
        match=r"Unknown setting settings\.defocus\.radius",
    ):
        renderer.render(_point_image(), settings={"defocus": {"radius": 3}})


def test_mismatched_depth_is_an_error(renderer: opendefocus.Renderer) -> None:
    depth = np.zeros((SIZE // 2, SIZE), dtype=np.float32)
    with pytest.raises(opendefocus.Error):
        renderer.render(_point_image(), depth=depth)


def test_wrong_dtype_is_a_type_error(renderer: opendefocus.Renderer) -> None:
    with pytest.raises(TypeError):
        renderer.render(cast("Any", _point_image().astype(np.float64)))
