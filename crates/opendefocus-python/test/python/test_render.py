"""Tests that render small images through the native renderer on the available GPU."""

from typing import Any, cast

import numpy as np
import opendefocus
import pytest

SIZE = 64
RADIUS = 6.0


@pytest.fixture(scope="module")
def renderer() -> opendefocus.Renderer:
    """One renderer for the module, as initializing the GPU is slow.

    Returns:
        The renderer.
    """
    return opendefocus.Renderer()


def _point_image() -> np.ndarray:
    """Builds a black image with one white pixel in the centre.

    Returns:
        The image, `float32` RGBA with shape (`SIZE`, `SIZE`, 4).
    """
    image = np.zeros((SIZE, SIZE, 4), dtype=np.float32)
    image[SIZE // 2, SIZE // 2] = 1.0
    return image


def _radius_settings() -> dict:
    """Builds a settings overlay that only sets the blur radius to `RADIUS`.

    Returns:
        The overlay dict.
    """
    return {"defocus": {"circle_of_confusion": {"size": RADIUS}}}


def test_device_is_named(renderer: opendefocus.Renderer) -> None:
    """The renderer reports the GPU adapter it uses."""
    assert renderer.device


def test_default_settings_are_nested_dicts() -> None:
    """`default_settings` returns the settings as nested dicts."""
    settings = opendefocus.default_settings()
    assert isinstance(settings["defocus"]["circle_of_confusion"]["size"], float)


def test_render_spreads_a_point_keeping_energy(renderer: opendefocus.Renderer) -> None:
    """A point spreads over the radius, keeps its energy and leaves the input as is."""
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
    """A depth map selects depth mode and renders finite values."""
    depth = np.full((SIZE, SIZE), 0.5, dtype=np.float32)
    result = renderer.render(_point_image(), depth=depth, settings=_radius_settings())
    assert result.shape == (SIZE, SIZE, 4)
    assert np.isfinite(result).all()


def test_render_takes_a_bokeh_image(renderer: opendefocus.Renderer) -> None:
    """A bokeh image selects the image filter and keeps the energy."""
    bokeh = np.ones((16, 16, 4), dtype=np.float32)
    result = renderer.render(_point_image(), bokeh=bokeh, settings=_radius_settings())
    assert np.isclose(result[..., 3].sum(), 1.0, rtol=0.01)


def test_render_takes_an_image_of_lens_dirt(renderer: opendefocus.Renderer) -> None:
    """Grey glass dims a wide blur by its grey, and only for the render that gets it."""
    settings = {
        "defocus": {"circle_of_confusion": {"size": 20.0, "max_size": 20.0}},
    }
    glass = np.full((8, 8, 3), 0.5, dtype=np.float32)
    clean = renderer.render(_point_image(), settings=settings)
    dirty = renderer.render(_point_image(), settings=settings, lens_dirt=glass)
    assert np.isclose(dirty[..., 0].sum(), 0.5 * clean[..., 0].sum(), rtol=0.01)
    assert np.isclose(dirty[..., 3].sum(), clean[..., 3].sum(), rtol=0.01)
    assert np.array_equal(renderer.render(_point_image(), settings=settings), clean)


def test_lens_dirt_needs_an_image(renderer: opendefocus.Renderer) -> None:
    """The effect without an image of the dirt is an error."""
    settings = opendefocus.Settings()
    settings.non_uniform.lens_dirt.enable = True
    with pytest.raises(opendefocus.Error, match="lens dirt"):
        renderer.render(_point_image(), settings=settings)


def test_water_map_places_the_drops(renderer: opendefocus.Renderer) -> None:
    """A white map has drops and a black one none, without other settings."""
    image = np.zeros((128, 128, 4), dtype=np.float32)
    image[...] = np.linspace(0.0, 1.0, 128, dtype=np.float32)[:, None]
    settings = opendefocus.Settings()
    settings.defocus.circle_of_confusion.size = 0.0
    settings.post.water_drops.amount = 1.0
    settings.post.water_drops.size = 0.1
    settings.post.water_drops.auto_blur = False
    dry = renderer.render(image, settings=settings)
    white = np.ones((8, 8, 1), dtype=np.float32)
    wet = renderer.render(image, settings=settings, water_map=white)
    assert not np.array_equal(wet, dry)
    black = renderer.render(image, settings=settings, water_map=0.0 * white)
    assert np.array_equal(black, dry)


def test_own_drops_need_a_water_map(renderer: opendefocus.Renderer) -> None:
    """Drops that come from a map without one are an error."""
    settings = opendefocus.Settings()
    settings.post.water_drops.enable = True
    settings.post.water_drops.map = opendefocus.settings.WaterMap.HEIGHT
    with pytest.raises(opendefocus.Error, match="water map"):
        renderer.render(_point_image(), settings=settings)


def test_render_accepts_non_contiguous_input(renderer: opendefocus.Renderer) -> None:
    """A Fortran-ordered image renders the same as a C-ordered one."""
    image = np.asfortranarray(_point_image())
    result = renderer.render(image, settings=_radius_settings())
    expected = renderer.render(_point_image(), settings=_radius_settings())
    assert np.array_equal(result, expected)


def test_render_takes_typed_settings(renderer: opendefocus.Renderer) -> None:
    """`Settings` renders the same as the equivalent dict overlay."""
    settings = opendefocus.Settings()
    settings.defocus.circle_of_confusion.size = RADIUS
    result = renderer.render(_point_image(), settings=settings)
    expected = renderer.render(_point_image(), settings=_radius_settings())
    assert np.array_equal(result, expected)


def test_lens_effects_are_centred_on_the_image(renderer: opendefocus.Renderer) -> None:
    """Lens effects are centred on the image: mirrored points get mirrored bokeh."""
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


def test_diffusion_and_bloom_scatter_light(renderer: opendefocus.Renderer) -> None:
    """Diffusion and bloom spread a highlight into a halo and keep light and alpha."""
    image = np.zeros((SIZE, SIZE, 4), dtype=np.float32)
    image[SIZE // 2, SIZE // 2] = 100.0
    settings = opendefocus.Settings()
    plain = renderer.render(image, settings=settings)
    settings.post.diffusion.enable = True
    settings.post.bloom.enable = True
    result = renderer.render(image, settings=settings)
    assert not np.allclose(result[..., :3], plain[..., :3])
    assert np.isclose(result[..., :3].sum(), plain[..., :3].sum(), rtol=1e-3)
    assert np.array_equal(result[..., 3], plain[..., 3])


def test_lateral_chromatic_aberration_moves_red_and_blue_apart(
    renderer: opendefocus.Renderer,
) -> None:
    """Red and blue of an off-centre point move apart; green and alpha stay."""
    image = np.zeros((SIZE, SIZE, 4), dtype=np.float32)
    image[..., 3] = 1.0
    y, x = SIZE // 2, SIZE - 8
    image[y, x, :3] = 10.0
    settings = opendefocus.Settings()
    plain = renderer.render(image, settings=settings)
    settings.post.lateral_chromatic_aberration.enable = True
    settings.post.lateral_chromatic_aberration.amount = 0.05
    result = renderer.render(image, settings=settings)
    columns = np.arange(SIZE, dtype=np.float64)

    def centroid(channel: int) -> float:
        weights = result[y - 4 : y + 5, :, channel].sum(axis=0).astype(np.float64)
        return float((weights * columns).sum() / weights.sum())

    assert centroid(0) > centroid(1) > centroid(2)
    assert np.array_equal(result[..., 1], plain[..., 1])
    assert np.array_equal(result[..., 3], plain[..., 3])


def test_unknown_setting_is_an_error(renderer: opendefocus.Renderer) -> None:
    """An unknown setting raises `Error` naming its path."""
    with pytest.raises(
        opendefocus.Error,
        match=r"Unknown setting settings\.defocus\.radius",
    ):
        renderer.render(_point_image(), settings={"defocus": {"radius": 3}})


def test_mismatched_depth_is_an_error(renderer: opendefocus.Renderer) -> None:
    """A depth map of another size raises `Error`."""
    depth = np.zeros((SIZE // 2, SIZE), dtype=np.float32)
    with pytest.raises(opendefocus.Error):
        renderer.render(_point_image(), depth=depth)


def test_wrong_dtype_is_a_type_error(renderer: opendefocus.Renderer) -> None:
    """A `float64` image raises `TypeError`."""
    with pytest.raises(TypeError):
        renderer.render(cast("Any", _point_image().astype(np.float64)))
