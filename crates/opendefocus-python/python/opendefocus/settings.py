"""Typed render settings: dataclasses with the defaults and layout of the Rust settings.

`Settings.to_dict` gives the nested dict that `Renderer.render` and the CLI's
`--settings` JSON take, and `Settings.from_dict` reads one back; keys that a dict
leaves out keep their defaults.
"""

from __future__ import annotations

import dataclasses
import typing
from dataclasses import dataclass, field
from enum import IntEnum
from typing import Any, Optional


class FilterType(IntEnum):
    """Shape of the generated bokeh."""

    DISC = 0
    BLADE = 1


class DefocusMode(IntEnum):
    """Whether the blur size is uniform or comes from a depth map."""

    TWO_D = 0
    DEPTH = 1


class Math(IntEnum):
    """How the depth map encodes distance."""

    REAL = 0
    ONE_DIVIDED_BY_Z = 1


class WorldUnit(IntEnum):
    """Unit of the depth values when a camera computes the circle of confusion."""

    MM = 0
    CM = 1
    DM = 2
    M = 3
    IN = 4
    FT = 5


class AxialAberrationType(IntEnum):
    """Colour pair that axial aberration splits the bokeh into."""

    RED_BLUE = 0
    BLUE_YELLOW = 1
    GREEN_PURPLE = 2


class ResultMode(IntEnum):
    """What the render outputs."""

    RESULT = 0
    FOCAL_PLANE_SETUP = 1


class Quality(IntEnum):
    """Render quality: Fast samples and upscales, Accurate integrates every pixel."""

    FAST = 0
    ACCURATE = 1


class FilterMode(IntEnum):
    """Source of the bokeh shape that the image is convolved with."""

    SIMPLE = 0
    BOKEH_CREATOR = 1
    IMAGE = 3


@dataclass
class Noise:
    """Noise in the generated bokeh.

    Attributes:
        size: Size of the noise pattern.
        intensity: Strength of the noise.
        octaves: Number of noise octaves.
        seed: Random seed.
    """

    size: float = 0.1
    intensity: float = 0.25
    octaves: int = 7
    seed: int = 0


@dataclass
class Bokeh:
    """Shape of the generated bokeh, used when the filter mode is `BOKEH_CREATOR`.

    Attributes:
        filter_type: Disc or bladed aperture.
        radius: Radius of the bokeh.
        ring_color: Brightness of the outer ring.
        inner_color: Brightness of the inside.
        ring_size: Width of the outer ring.
        outer_blur: Softness of the outer edge.
        inner_blur: Softness of the ring's inner edge.
        blades: Number of aperture blades.
        angle: Rotation in degrees.
        curvature: Roundness of the blades.
        noise: Noise in the bokeh.
        aspect_ratio: Horizontal stretch of the bokeh.
    """

    filter_type: FilterType = FilterType.DISC
    radius: float = 1.0
    ring_color: float = 1.0
    inner_color: float = 0.4
    ring_size: float = 0.1
    outer_blur: float = 0.1
    inner_blur: float = 0.05
    blades: int = 5
    angle: float = 0.0
    curvature: float = 0.5
    noise: Noise = field(default_factory=Noise)
    aspect_ratio: float = 1.0


@dataclass
class Filmback:
    """Camera sensor size in millimetres.

    Attributes:
        width: Sensor width.
        height: Sensor height.
    """

    width: float = 24.576
    height: float = 18.672


@dataclass
class Resolution:
    """Resolution the camera records at.

    Attributes:
        width: Width in pixels.
        height: Height in pixels.
    """

    width: int = 1920
    height: int = 1080


@dataclass
class CameraData:
    """Physical camera that computes the circle of confusion from depth.

    Attributes:
        focal_length: Focal length in millimetres.
        f_stop: Aperture.
        filmback: Sensor size.
        near_field: Nearest distance in the depth map.
        far_field: Farthest distance in the depth map.
        world_unit: Unit of the depth values.
        resolution: Resolution the camera records at.
    """

    focal_length: float = 50.0
    f_stop: float = 16.0
    filmback: Filmback = field(default_factory=Filmback)
    near_field: float = 0.1
    far_field: float = 10000.0
    world_unit: WorldUnit = WorldUnit.M
    resolution: Resolution = field(default_factory=Resolution)


@dataclass
class CircleOfConfusion:
    """How depth turns into blur size.

    Attributes:
        size: Blur radius in pixels; in 2D mode the radius of the whole image.
        max_size: Largest blur radius in pixels.
        math: How the depth map encodes distance.
        focal_plane: Depth that is in focus.
        protect: Depth range around the focal plane that stays sharp.
        pixel_aspect: Pixel aspect ratio.
        camera_data: Camera that computes the blur size, or `None` to use `size`.
    """

    size: float = 5.0
    max_size: float = 10.0
    math: Math = Math.ONE_DIVIDED_BY_Z
    focal_plane: float = 0.0
    protect: float = 0.0
    pixel_aspect: float = 1.0
    camera_data: Optional[CameraData] = None  # noqa: UP045 - runtime annotations on Python 3.9


@dataclass
class Defocus:
    """Blur size and defocus mode.

    Attributes:
        defocus_mode: Uniform 2D blur or depth based; `render` sets `DEPTH` when
            given a depth map.
        circle_of_confusion: How depth turns into blur size.
        show_image: Show the image.
        camera_max_size: Largest blur radius when a camera computes it.
        use_camera_focal: Use the camera's focus distance.
        use_direct_math: Use the depth input as the blur size directly.
        focal_plane_offset: Offset added to the focal plane.
        size_multiplier: Multiplier on every blur radius.
        proxy_scale: Scale of a proxy render, or `None` for full resolution.
        gamma_correction: Gamma that boosts bright bokeh.
    """

    defocus_mode: DefocusMode = DefocusMode.TWO_D
    circle_of_confusion: CircleOfConfusion = field(default_factory=CircleOfConfusion)
    show_image: bool = False
    camera_max_size: float = 10.0
    use_camera_focal: bool = True
    use_direct_math: bool = False
    focal_plane_offset: float = 0.0
    size_multiplier: float = 1.0
    proxy_scale: Optional[float] = None  # noqa: UP045 - runtime annotations on Python 3.9
    gamma_correction: float = 1.0


@dataclass
class Catseye:
    """Catseye bokeh towards the edges of the frame.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect.
        gamma: Gamma of the effect.
        softness: Softness of the clipped edge.
        inverse: Invert the effect.
        inverse_foreground: Invert the effect in the foreground.
        relative_to_screen: Make the effect relative to the screen size.
    """

    enable: bool = False
    amount: float = 0.5
    gamma: float = 1.0
    softness: float = 0.2
    inverse: bool = False
    inverse_foreground: bool = True
    relative_to_screen: bool = False


@dataclass
class AxialAberration:
    """Axial chromatic aberration: colour fringes in front of and behind focus.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect.
        color_type: Colour pair of the fringes.
    """

    enable: bool = False
    amount: float = 0.5
    color_type: AxialAberrationType = AxialAberrationType.RED_BLUE


@dataclass
class Astigmatism:
    """Astigmatism of the lens.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect.
        gamma: Gamma of the effect.
    """

    enable: bool = False
    amount: float = 0.5
    gamma: float = 1.0


@dataclass
class Barndoors:
    """Barndoors: bokeh cut off by flaps in front of the lens.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect.
        gamma: Gamma of the effect.
        inverse: Invert the effect.
        inverse_foreground: Invert the effect in the foreground.
        top: Position of the top flap.
        bottom: Position of the bottom flap.
        left: Position of the left flap.
        right: Position of the right flap.
    """

    enable: bool = False
    amount: float = 0.5
    gamma: float = 1.0
    inverse: bool = False
    inverse_foreground: bool = True
    top: float = 100.0
    bottom: float = 100.0
    left: float = 100.0
    right: float = 100.0


@dataclass
class NonUniform:
    """Lens effects that change the bokeh across the frame.

    Attributes:
        catseye: Catseye bokeh.
        axial_aberration: Axial chromatic aberration.
        astigmatism: Astigmatism.
        barndoors: Barndoors.
        inverse_foreground: Invert the effects in the foreground.
        eclipsed_bokeh: Let the blurred foreground cut into the bokeh behind it,
            as a real lens does; depth mode only.
    """

    catseye: Catseye = field(default_factory=Catseye)
    axial_aberration: AxialAberration = field(default_factory=AxialAberration)
    astigmatism: Astigmatism = field(default_factory=Astigmatism)
    barndoors: Barndoors = field(default_factory=Barndoors)
    inverse_foreground: bool = True
    eclipsed_bokeh: bool = False


@dataclass
class UVector2:
    """Unsigned integer pair.

    Attributes:
        x: Horizontal value.
        y: Vertical value.
    """

    x: int = 0
    y: int = 0


@dataclass
class Vector2:
    """Float pair.

    Attributes:
        x: Horizontal value.
        y: Vertical value.
    """

    x: float = 0.0
    y: float = 0.0


@dataclass
class Filter:
    """Bokeh shape that the image is convolved with.

    Attributes:
        preview: Output the filter instead of the render.
        resolution: Resolution of the generated filter.
        mode: Source of the bokeh shape; `render` sets `IMAGE` when given a bokeh image.
    """

    preview: bool = False
    resolution: int = 256
    mode: FilterMode = FilterMode.SIMPLE


@dataclass
class Render:
    """How the render runs.

    Attributes:
        result_mode: Render the result or the focal plane setup.
        resolution: Render resolution; zero uses the image size.
        center: Centre point of the render.
        quality: Fast or Accurate.
        farm_quality: Quality on a render farm.
        gui: Whether a host GUI is attached; `render` turns it off.
        inverse_y: Flip the vertical axis.
        use_gpu_if_available: Use the GPU if one is available.
        filter: Bokeh shape that the image is convolved with.
        timeout: Seconds before a render is stopped, or `None` for the default of 60.
        device_name: Set by the renderer to the adapter it uses.
    """

    result_mode: ResultMode = ResultMode.RESULT
    resolution: UVector2 = field(default_factory=UVector2)
    center: Vector2 = field(default_factory=Vector2)
    quality: Quality = Quality.FAST
    farm_quality: Quality = Quality.ACCURATE
    gui: bool = True
    inverse_y: bool = False
    use_gpu_if_available: bool = True
    filter: Filter = field(default_factory=Filter)
    timeout: Optional[int] = None  # noqa: UP045 - runtime annotations on Python 3.9
    device_name: Optional[str] = None  # noqa: UP045 - runtime annotations on Python 3.9


@dataclass
class Settings:
    """All render settings, with the defaults of the renderer.

    Attributes:
        bokeh: Shape of the generated bokeh.
        defocus: Blur size and defocus mode.
        non_uniform: Lens effects that change the bokeh across the frame.
        render: How the render runs.
    """

    bokeh: Bokeh = field(default_factory=Bokeh)
    defocus: Defocus = field(default_factory=Defocus)
    non_uniform: NonUniform = field(default_factory=NonUniform)
    render: Render = field(default_factory=Render)

    def to_dict(self) -> dict[str, Any]:
        """Returns the settings as a nested dict that `json.dumps` can write.

        Returns:
            The settings, with enums as their integer values.
        """
        return dataclasses.asdict(self)

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> Settings:
        """Builds settings from a nested dict, such as one read with `json.load`.

        Args:
            data: Settings to set; keys it leaves out keep their defaults.

        Returns:
            The settings.

        Raises:
            TypeError: When `data` has a key that the settings do not have.
            ValueError: When an enum value is unknown.
        """
        return _build(cls, data)


_Dataclass = typing.TypeVar("_Dataclass")


def _build(cls: type[_Dataclass], data: dict[str, Any]) -> _Dataclass:
    """Builds the dataclass `cls` from `data`, converting nested dicts and enum values.

    Args:
        cls: Dataclass to build.
        data: Fields to set; unknown keys reach the constructor, which rejects them.

    Returns:
        The dataclass.
    """
    hints = typing.get_type_hints(cls)
    return cls(**{key: _convert(hints.get(key), value) for key, value in data.items()})


def _convert(kind: Any, value: Any) -> Any:  # noqa: ANN401 - any field type and value
    """Converts a dict value to the field type `kind`.

    Args:
        kind: Annotated type of the field, `Optional` included, or `None` for an
            unknown key.
        value: Value from the dict.

    Returns:
        A dataclass for a nested dict, an enum member for an enum field, otherwise
        `value`.
    """
    if value is None:
        return None
    kind = next((arg for arg in typing.get_args(kind) if arg is not type(None)), kind)
    if dataclasses.is_dataclass(kind) and isinstance(kind, type):
        return _build(kind, value)
    if isinstance(kind, type) and issubclass(kind, IntEnum):
        return kind(value)
    return value
