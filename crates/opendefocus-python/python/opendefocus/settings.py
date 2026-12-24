"""Typed render settings: dataclasses with the defaults and layout of the Rust settings.

`Settings.to_dict` gives the nested dict that `Renderer.render` and the CLI's
`--settings` JSON take, and `Settings.from_dict` reads one back; keys that a dict
leaves out keep their defaults.

The user guide explains each effect with examples:
https://opendefocus.github.io/opendefocus/user_guide.html. Ranges in the field
descriptions are those of the OpenFX plugin.
"""

from __future__ import annotations

import dataclasses
import typing
from dataclasses import dataclass, field
from enum import IntEnum
from typing import Any, Optional


class FilterType(IntEnum):
    """Shape of the generated bokeh.

    Attributes:
        DISC: Round.
        BLADE: A polygon of aperture blades.
    """

    DISC = 0
    BLADE = 1


class DefocusMode(IntEnum):
    """Where the blur size comes from.

    Attributes:
        TWO_D: One blur size for the whole image.
        DEPTH: A blur size per pixel from the depth map.
    """

    TWO_D = 0
    DEPTH = 1


class Math(IntEnum):
    """How the depth map encodes distance.

    See https://opendefocus.github.io/opendefocus/detailed/depth_math.html.

    Attributes:
        REAL: Distance from the camera.
        ONE_DIVIDED_BY_Z: 1/Z, as Nuke and RenderMan write depth.
    """

    REAL = 0
    ONE_DIVIDED_BY_Z = 1


class WorldUnit(IntEnum):
    """Unit of the depth values and the focal plane when the camera is used.

    Attributes:
        MM: Millimetres.
        CM: Centimetres.
        DM: Decimetres.
        M: Metres.
        IN: Inches.
        FT: Feet.
    """

    MM = 0
    CM = 1
    DM = 2
    M = 3
    IN = 4
    FT = 5


class WaterMap(IntEnum):
    """What the `water_map` image of `Renderer.render` does to the water drops.

    See https://opendefocus.github.io/opendefocus/detailed/water_drops.html.

    Attributes:
        NONE: No map is used.
        PLACEMENT: Where the drops land: white has as many as set, black has none.
        HEIGHT: The height of the water, 0 (dry glass) to 1 (as high as `size`). It
            replaces the random drops.
    """

    NONE = 0
    PLACEMENT = 1
    HEIGHT = 2


class AxialAberrationType(IntEnum):
    """Colour pair of the axial aberration fringes.

    Attributes:
        RED_BLUE: Red and blue fringes.
        BLUE_YELLOW: Blue and yellow fringes.
        GREEN_PURPLE: Green and purple fringes.
        CUSTOM: The fringes in `front_color` and `back_color`.
    """

    RED_BLUE = 0
    BLUE_YELLOW = 1
    GREEN_PURPLE = 2
    CUSTOM = 3


class ResultMode(IntEnum):
    """What the render outputs.

    Attributes:
        RESULT: The defocused image.
        FOCAL_PLANE_SETUP: An overlay that shows which depths are in focus, in front
            of and behind it.
        BOKEH: The bokeh shape alone, as large as fits the image.
        BOKEH_GRID: Points of light over the image, each as the disc that the lens
            effects make of it there. Like BOKEH it only uses the size of the image.
    """

    RESULT = 0
    FOCAL_PLANE_SETUP = 1
    BOKEH = 2
    BOKEH_GRID = 3


class Quality(IntEnum):
    """Render quality.

    See https://opendefocus.github.io/opendefocus/quickstart/quality.html.

    Attributes:
        UNIFIED: Renders occlusion edges and focus transitions exactly and the rest
            at half resolution. The default. `FAST` is its former name.
        ACCURATE: Uses every source pixel everywhere; several times slower.
    """

    UNIFIED = 0
    FAST = 0
    ACCURATE = 1


class FilterMode(IntEnum):
    """Source of the bokeh shape that the image is convolved with.

    Attributes:
        SIMPLE: The fast built-in disc; the `Bokeh` settings are ignored.
        BOKEH_CREATOR: A bokeh generated from the `Bokeh` settings.
        IMAGE: The `bokeh` image passed to `render`, which sets this mode itself.
    """

    SIMPLE = 0
    BOKEH_CREATOR = 1
    IMAGE = 3


@dataclass
class Noise:
    """Noise in the generated bokeh shape.

    Attributes:
        size: Scale of the noise, 0 to 10.
        intensity: Strength of the noise, 0 to 1.
        octaves: Detail levels of the noise, 1 to 16.
        seed: Seed of the noise.
    """

    size: float = 0.1
    intensity: float = 0.25
    octaves: int = 7
    seed: int = 0


@dataclass
class Rings:
    """Onion rings in the generated bokeh shape.

    Moulded lens elements leave these fine rings in a disc.

    Attributes:
        count: Number of rings from the centre to the rim, 1 to 50.
        intensity: Strength of the rings, 0 (off) to 1.
    """

    count: int = 10
    intensity: float = 0.0


@dataclass
class Bokeh:
    """Generated bokeh shape, used when `Filter.mode` is `FilterMode.BOKEH_CREATOR`.

    See https://opendefocus.github.io/opendefocus/detailed/bokeh.html.

    Attributes:
        filter_type: Round disc or polygon blades.
        radius: Radius of the bokeh kernel, 0 to 100.
        ring_color: Brightness of the bokeh ring, 0 to 10.
        inner_color: Brightness of the bokeh interior, 0 to 10.
        ring_size: Width of the bokeh ring, 0 to 1.
        outer_blur: Softness of the outer edge, 0 to 1.
        inner_blur: Softness of the inner edge, 0 to 1.
        blades: Number of aperture blades for `FilterType.BLADE`, 3 to 64.
        angle: Rotation of the bokeh shape in degrees, -360 to 360.
        curvature: How round the blade edges are, 0 to 1.
        noise: Noise in the bokeh shape.
        rings: Onion rings in the interior of the bokeh shape.
        aspect_ratio: Squeeze of the bokeh shape, 0 to 10; 1 is round.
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
    rings: Rings = field(default_factory=Rings)
    aspect_ratio: float = 1.0


@dataclass
class Filmback:
    """Camera sensor size.

    Attributes:
        width: Sensor width in millimetres.
        height: Sensor height in millimetres.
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
    """Physical camera that computes the blur size from depth.

    The camera is used when `CircleOfConfusion.camera_data` is set, in depth mode,
    and when `Defocus.use_direct_math` is off. See
    https://opendefocus.github.io/opendefocus/detailed/camera_input.html.

    Attributes:
        focal_length: Lens focal length in millimetres.
        f_stop: Lens aperture; lower values give a larger defocus.
        filmback: Sensor size.
        near_field: Near field distance for depth of field.
        far_field: Far field distance for depth of field.
        world_unit: Unit of the depth values and the focal plane.
        resolution: Resolution the camera records at; used only when
            `Defocus.use_camera_focal` is off.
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
    """How depth turns into a blur size.

    See https://opendefocus.github.io/opendefocus/detailed/defocus_size.html and
    https://opendefocus.github.io/opendefocus/detailed/focal_plane_setup.html.

    Attributes:
        size: Blur radius in pixels: of the whole image in 2D mode, of the far field
            in depth mode.
        max_size: In depth mode, the blur radius of the near field and the largest
            radius anywhere, in pixels.
        math: How the depth map encodes distance.
        focal_plane: Depth value that stays in focus. With the camera, a positive
            distance in `CameraData.world_unit`.
        protect: Width of the in-focus band around the focal plane.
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
class HighlightBoost:
    """Highlight boost: lifts bright and clipped lights before the blur.

    See https://opendefocus.github.io/opendefocus/detailed/highlight_boost.html.

    Attributes:
        enable: Turn the boost on.
        amount: How much brighter the highlights get, 0 or more: 1 doubles them, 10
            makes them eleven times as bright.
        threshold: Brightness above which the boost starts, 0 or more.
        maximum: The boost never makes a pixel brighter than this, and leaves brighter
            pixels alone.
        adapt: How far the boost gives way where bright areas fill the blur, from 0 to
            1. At 0 every highlight gets the full boost.
    """

    enable: bool = False
    amount: float = 10.0
    threshold: float = 0.8
    maximum: float = 20.0
    adapt: float = 1.0


@dataclass
class Iris:
    """Iris: the f-stop of the camera shapes the bokeh, not only its size.

    It needs `CircleOfConfusion.camera_data`. See
    https://opendefocus.github.io/opendefocus/detailed/camera_input.html.

    Attributes:
        enable: Turn the effect on.
        wide_open_f_stop: Widest f-stop of the lens, where the bokeh is round and the
            catseye full.
        rotation_per_stop: Degrees that the blades turn with every stop.
    """

    enable: bool = False
    wide_open_f_stop: float = 1.4
    rotation_per_stop: float = 5.0


@dataclass
class Defocus:
    """Blur size and defocus mode.

    Attributes:
        defocus_mode: 2D or depth; `render` sets `DefocusMode.DEPTH` when it gets a
            depth map.
        circle_of_confusion: How depth turns into a blur size.
        show_image: Show the image under the focal plane setup overlay.
        camera_max_size: Largest blur radius in pixels when the camera is used; it
            replaces `CircleOfConfusion.max_size`.
        use_camera_focal: Take the camera's recording resolution from the image
            instead of `CameraData.resolution`.
        use_direct_math: Read each depth value as the blur radius in pixels.
        focal_plane_offset: Offset added to the focal plane.
        size_multiplier: Scales the final blur size, 0 to 10.
        proxy_scale: Scale of a proxy render, which scales the blur size, or `None`
            for full resolution.
        gamma_correction: Deprecated and ignored: it never had an effect. Use
            `highlight_boost`.
        highlight_boost: Lifts bright lights before the blur.
        iris: Shapes the bokeh by the f-stop of the camera.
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
    highlight_boost: HighlightBoost = field(default_factory=HighlightBoost)
    iris: Iris = field(default_factory=Iris)


@dataclass
class Catseye:
    """Catseye: bokeh cut by the distance to the lens centre.

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/catseye.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect, -2 to 2.
        gamma: How the effect grows towards the edge, 0.01 to 10. Above 1 it
            starts closer to the centre, below 1 it stays near the edge.
        softness: Softness of the catseye edges, 0 to 1.
        inverse: Invert the effect.
        inverse_foreground: Invert the effect in the foreground.
        relative_to_screen: Make the effect relative to the screen size.
        start: Distance from the lens centre up to which the bokeh is whole, 0 (centre)
            to 1 (corners).
        end: Distance from which the effect has its full strength.
    """

    enable: bool = False
    amount: float = 0.5
    gamma: float = 1.0
    softness: float = 0.2
    inverse: bool = False
    inverse_foreground: bool = True
    relative_to_screen: bool = False
    start: float = 0.0
    end: float = 0.0


@dataclass
class AxialAberration:
    """Axial aberration: colour fringes from light focusing at different distances.

    See
    https://opendefocus.github.io/opendefocus/detailed/non_uniform/axial_aberration.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect, -10 to 10.
        color_type: Colour pair of the fringes.
        front_color: Linear RGB of the fringe in front of focus with `CUSTOM`. Only the
            ratios count: white gives no fringe.
        back_color: Linear RGB of the fringe behind focus with `CUSTOM`.
    """

    enable: bool = False
    amount: float = 0.5
    color_type: AxialAberrationType = AxialAberrationType.RED_BLUE
    front_color: tuple[float, float, float] = (1.0, 0.5, 0.0)
    back_color: tuple[float, float, float] = (0.0, 0.5, 1.0)


@dataclass
class SphericalAberration:
    """Spherical aberration: a bright rim behind focus and a bright core in front.

    See
    https://opendefocus.github.io/opendefocus/detailed/non_uniform/spherical_aberration.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect, -1 to 1. Negative values swap the sides of
            focus.
    """

    enable: bool = False
    amount: float = 0.5


@dataclass
class Coma:
    """Coma: a bokeh with a bright and a dim side, more towards the frame corners.

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/coma.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect in the corners, -1 to 1. The tail points away
            from the centre, or towards it for a negative amount.
    """

    enable: bool = False
    amount: float = 0.5


@dataclass
class Shimmer:
    """Shimmer: soft, tinted bands inside the bokeh that differ per disc.

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/shimmer.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the pattern, 0 to 1.
        color: Strength of the colours of the bands, 0 to 1.
        rainbow: How far the glass parts the colours, from 0 (an orange and a blue side
            to every band) to 1 (a full rainbow).
        softness: Look of the pattern, from 0 (thin, sharp lines) to 1 (broad, soft
            bands).
        scale: Size of the pattern as a share of the frame width, above 0. Smaller is
            finer.
        angle: Angle of the bands in degrees.
        seed: Picks another part of the pattern.
    """

    enable: bool = False
    amount: float = 0.6
    color: float = 0.6
    rainbow: float = 0.5
    softness: float = 0.9
    scale: float = 0.35
    angle: float = 25.0
    seed: int = 0


@dataclass
class LensDirt:
    """Lens dirt: dust and scratches on the front glass that show inside the bokeh.

    It needs an image of the dirt, the `lens_dirt` argument of `Renderer.render`, which
    also enables it.

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/lens_dirt.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the dirt, from 0 (clean glass) to 1 (as in the image).
        size: Part of the image that one disc covers, as a share of its shorter side,
            above 0.
        shift: How far that part moves for a light in a corner of the frame, as a share
            of half the shorter side of the image.
    """

    enable: bool = False
    amount: float = 1.0
    size: float = 0.5
    shift: float = 0.5


@dataclass
class FieldCurvature:
    """Field curvature: corners that focus at another distance than the centre.

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/field_curvature.html.

    Attributes:
        enable: Turn the effect on.
        amount: Change of the blur radius at the frame corners in pixels. Positive
            focuses the corners closer to the camera, negative farther away.
    """

    enable: bool = False
    amount: float = 10.0


@dataclass
class FocusTilt:
    """Focus tilt: one side of the frame focuses closer than the other.

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/focus_tilt.html.

    Attributes:
        enable: Turn the effect on.
        amount: Change of the blur radius in pixels at the distance of the frame corners
            from the lens centre. Positive focuses the side that `angle` points at
            closer to the camera, negative farther away.
        angle: Direction of the lean in degrees, counterclockwise: 0 is right, 90 is up.
    """

    enable: bool = False
    amount: float = 10.0
    angle: float = -90.0


@dataclass
class Astigmatism:
    """Astigmatism: bokeh stretched towards the image edges.

    See
    https://opendefocus.github.io/opendefocus/detailed/non_uniform/astigmatism.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect, -10 to 10.
        gamma: How the effect grows towards the edge, 0.01 to 10. Above 1 it
            starts closer to the centre, below 1 it stays near the edge.
    """

    enable: bool = False
    amount: float = 0.5
    gamma: float = 1.0


@dataclass
class Barndoors:
    """Barndoors: part of the aperture blocked by matte box doors.

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/barndoors.html.

    Attributes:
        enable: Turn the effect on.
        amount: Strength of the effect, -10 to 10.
        gamma: Gamma correction of the effect, 0.01 to 10.
        inverse: Invert the effect.
        inverse_foreground: Invert the effect in the foreground.
        top: Position of the top door, 0 to 1000.
        bottom: Position of the bottom door, 0 to 1000.
        left: Position of the left door, 0 to 1000.
        right: Position of the right door, 0 to 1000.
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

    See https://opendefocus.github.io/opendefocus/detailed/non_uniform/index.html.

    Attributes:
        catseye: Catseye.
        axial_aberration: Axial aberration.
        spherical_aberration: Spherical aberration.
        coma: Coma.
        shimmer: Shimmer.
        lens_dirt: Lens dirt.
        field_curvature: Field curvature.
        focus_tilt: Focus tilt.
        astigmatism: Astigmatism.
        barndoors: Barndoors.
        inverse_foreground: Turn the bokeh and invert the effects in the foreground.
        eclipsed_bokeh: Let the blurred foreground cut into the bokeh behind it, as
            a real lens does. Needs depth.
    """

    catseye: Catseye = field(default_factory=Catseye)
    axial_aberration: AxialAberration = field(default_factory=AxialAberration)
    spherical_aberration: SphericalAberration = field(
        default_factory=SphericalAberration,
    )
    coma: Coma = field(default_factory=Coma)
    shimmer: Shimmer = field(default_factory=Shimmer)
    lens_dirt: LensDirt = field(default_factory=LensDirt)
    field_curvature: FieldCurvature = field(default_factory=FieldCurvature)
    focus_tilt: FocusTilt = field(default_factory=FocusTilt)
    astigmatism: Astigmatism = field(default_factory=Astigmatism)
    barndoors: Barndoors = field(default_factory=Barndoors)
    inverse_foreground: bool = True
    eclipsed_bokeh: bool = False


@dataclass
class LateralChromaticAberration:
    """Lateral chromatic aberration: red and blue magnified differently.

    Colour fringes grow towards the frame edge on sharp and blurred detail alike. Green
    and alpha stay. The centre is `render.center`.

    See https://opendefocus.github.io/opendefocus/detailed/post_effects.html.

    Attributes:
        enable: Turn the effect on.
        amount: Red-blue separation at the frame corner as a share of the frame
            diagonal, -0.05 to 0.05. A negative amount swaps the sides.
        gamma: Growth of the shift with the distance from the centre, above 0 up to
            4. 1 is linear, a pure magnification difference.
    """

    enable: bool = False
    amount: float = 0.002
    gamma: float = 1.0


@dataclass
class Diffusion:
    """Diffusion filter or veiling glare: a share of all light scatters into a halo.

    The total light stays the same and alpha does not scatter.

    See https://opendefocus.github.io/opendefocus/detailed/post_effects.html.

    Attributes:
        enable: Turn the effect on.
        amount: Share of the light that scatters into the halo, 0 to 1.
        size: Halo radius as a share of the frame width, 0 to 1.
    """

    enable: bool = False
    amount: float = 0.2
    size: float = 0.02


@dataclass
class Bloom:
    """Bloom: the light above a threshold scatters into a soft halo around highlights.

    The total light stays the same and alpha does not scatter.

    See https://opendefocus.github.io/opendefocus/detailed/post_effects.html.

    Attributes:
        enable: Turn the effect on.
        amount: Share of the light above the threshold that scatters into the halo,
            0 to 1.
        size: Halo radius as a share of the frame width, 0 to 1.
        threshold: Luminance above which light scatters, in linear scene units, 0
            to 1000. The change is gradual over half the threshold on either side.
    """

    enable: bool = False
    amount: float = 0.1
    size: float = 0.05
    threshold: float = 1.0


@dataclass
class Vignetting:
    """Vignetting: the frame darkens towards the corners, whatever is in focus.

    See https://opendefocus.github.io/opendefocus/detailed/post_effects.html.

    Attributes:
        enable: Turn the effect on.
        amount: Share of the light that the frame corners lose, 0 to 1.
        start: Distance from the lens centre at which the darkening starts, 0 (the
            centre) to below 1 (the corners).
        falloff: How the light falls off, above 0 up to 10. 1 is even, more keeps the
            middle brighter.
    """

    enable: bool = False
    amount: float = 0.4
    start: float = 0.0
    falloff: float = 2.0


@dataclass
class WaterDrops:
    """Water drops on glass in front of the lens, each with a small, bent view.

    Alpha does not change.

    See https://opendefocus.github.io/opendefocus/detailed/water_drops.html.

    Attributes:
        enable: Turn the effect on.
        amount: How many drops lie on the glass, 0 to 1.
        size: Radius of the largest drops as a share of the frame width, 0 to 0.25.
        fine_drops: How many small drops there are between the large ones, 0 to 1.
        irregularity: How far the outlines stray from round, 0 to 1.
        running: How many drops run down the glass, 0 to 1.
        speed: How fast the drops run, land and dry up; 1 looks real at 24 frames
            per second, 0 stops them.
        angle: Direction in degrees in which the drops run: 0 is straight down,
            positive to the left.
        frame: Frame number, which with the speed decides where the drops are. Set
            it for every frame of a sequence.
        refraction: How far from its place the edge of a drop looks, as a share of
            half the frame diagonal, 0 to 1.
        dispersion: How far the drops spread the colours, 0 to 0.25; water has 0.02.
        edges: How dark the edges of the drops are, 0 to 1.
        auto_blur: Blur the drops as the focus blurs glass in front of the lens.
        distance: Distance of the glass from the camera in the units of the depth,
            above 0; used by the automatic blur with depth.
        blur: Without auto_blur, radius in pixels of the blur of the drops; 0 is
            in focus.
        brightness: Gain on the light in the drops, 0 or more; 1 is real.
        seed: Selects the random drops.
        map: What the `water_map` image of `Renderer.render` does.
    """

    enable: bool = False
    amount: float = 0.4
    size: float = 0.015
    fine_drops: float = 0.5
    irregularity: float = 0.5
    running: float = 0.3
    speed: float = 1.0
    angle: float = 0.0
    frame: float = 0.0
    refraction: float = 0.35
    dispersion: float = 0.08
    edges: float = 0.4
    auto_blur: bool = True
    distance: float = 0.1
    blur: float = 0.0
    brightness: float = 1.0
    seed: int = 0
    map: WaterMap = WaterMap.NONE


@dataclass
class WetLens:
    """Water on the front glass of the lens, far out of focus.

    Lights throw flares through it, large see-through planes light up when a light
    comes near, and in daylight it shows as soft drops. Alpha does not change.

    See https://opendefocus.github.io/opendefocus/detailed/wet_lens.html.

    Attributes:
        enable: Turn the effect on.
        threshold: Luminance above which light flares and lights up planes, 0 or more.
        flares: Share of the light that the water bends into flares, 0 or more.
        flare_size: How far the flares reach from their light, as a share of the
            frame height, 0 to 2.
        variation: How much the flares at the two sides of the frame differ, 0 to 4:
            0 is a very long lens, 2 a wide one.
        detail: How fine the flares are, 0 (broad, smooth veils with a crisp edge) to
            1 (many folds and rays).
        amount: How much water that flares lies on the glass, 0 to 1 (covered). Clear
            glass leaves a light clean.
        planes: Share of the light that the planes catch, 0 or more.
        plane_count: Number of planes, 0 to 8.
        plane_size: Radius of the planes as a share of the frame height, 0 to 2.
        streaks: Contrast of the fine streaks in the planes, 0 to 1.
        drops: How many soft drops there are, 0 to 1.
        drop_size: Radius of the soft drops as a share of the frame height, 0 to
            0.25.
        speed: How fast the water creeps down the glass; 0 stops it.
        frame: Frame number, which with the speed decides where the water is. Set
            it for every frame of a sequence.
        seed: Selects the random water.
    """

    enable: bool = False
    threshold: float = 1.0
    flares: float = 0.5
    flare_size: float = 0.4
    variation: float = 2.0
    detail: float = 0.3
    amount: float = 0.35
    planes: float = 0.5
    plane_count: int = 4
    plane_size: float = 0.33
    streaks: float = 0.15
    drops: float = 0.0
    drop_size: float = 0.039
    speed: float = 1.0
    frame: float = 0.0
    seed: int = 0


@dataclass
class Post:
    """Effects on the formed image: water drops, colour fringes, diffusion, bloom.

    Attributes:
        water_drops: Water drops.
        wet_lens: Water on the front glass, out of focus.
        lateral_chromatic_aberration: Lateral chromatic aberration.
        diffusion: Diffusion filter.
        bloom: Bloom.
        vignetting: Vignetting.
    """

    water_drops: WaterDrops = field(default_factory=WaterDrops)
    wet_lens: WetLens = field(default_factory=WetLens)
    lateral_chromatic_aberration: LateralChromaticAberration = field(
        default_factory=LateralChromaticAberration,
    )
    diffusion: Diffusion = field(default_factory=Diffusion)
    bloom: Bloom = field(default_factory=Bloom)
    vignetting: Vignetting = field(default_factory=Vignetting)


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
        preview: Output the bokeh shape instead of the render.
        resolution: Resolution of the generated bokeh in pixels.
        mode: Source of the bokeh shape; `render` sets `FilterMode.IMAGE` when it
            gets a bokeh image.
    """

    preview: bool = False
    resolution: int = 256
    mode: FilterMode = FilterMode.SIMPLE


@dataclass
class Render:
    """How the render runs.

    Attributes:
        result_mode: Output the result or a view of the lens or the focus.
        bokeh_grid_in_front: Show the discs of the bokeh grid in front of focus instead
            of behind it.
        resolution: Set by `render` to the image size.
        center: Optical centre of the lens effects in pixels; `render` sets the
            image centre when it is (0, 0).
        quality: Quality in a host with a GUI. Python renders use `farm_quality`.
        farm_quality: Quality of Python, command-line and render farm renders.
        gui: Whether a host GUI is attached; `render` turns it off.
        inverse_y: Flip the vertical axis of the lens effects.
        use_gpu_if_available: Not used by the renderer.
        filter: Bokeh shape that the image is convolved with.
        timeout: Not used by the renderer.
        device_name: Set by the renderer to the GPU adapter it uses.
    """

    result_mode: ResultMode = ResultMode.RESULT
    bokeh_grid_in_front: bool = False
    resolution: UVector2 = field(default_factory=UVector2)
    center: Vector2 = field(default_factory=Vector2)
    quality: Quality = Quality.UNIFIED
    farm_quality: Quality = Quality.UNIFIED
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
        bokeh: Generated bokeh shape.
        defocus: Blur size and defocus mode.
        non_uniform: Lens effects that change the bokeh across the frame.
        post: Effects on the formed image, such as bloom and vignetting.
        render: How the render runs.
    """

    bokeh: Bokeh = field(default_factory=Bokeh)
    defocus: Defocus = field(default_factory=Defocus)
    non_uniform: NonUniform = field(default_factory=NonUniform)
    post: Post = field(default_factory=Post)
    render: Render = field(default_factory=Render)

    def to_dict(self) -> dict[str, Any]:
        """Returns the settings as a nested dict that `json.dumps` can write.

        Returns:
            The settings, with enums as their integer values and tuples as lists.
        """
        return dataclasses.asdict(self, dict_factory=_json_dict)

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


def _json_dict(fields: list[tuple[str, Any]]) -> dict[str, Any]:
    """Collects the fields of a dataclass into the dict that reading JSON gives.

    Args:
        fields: Names and values of the fields.

    Returns:
        The fields, with tuples as lists.
    """
    return {
        name: list(value) if isinstance(value, tuple) else value
        for name, value in fields
    }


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
        A dataclass for a nested dict, an enum member for an enum field, a tuple for
        a tuple field, otherwise `value`.
    """
    if value is None:
        return None
    if typing.get_origin(kind) is tuple:
        return tuple(value)
    kind = next((arg for arg in typing.get_args(kind) if arg is not type(None)), kind)
    if dataclasses.is_dataclass(kind) and isinstance(kind, type):
        return _build(kind, value)
    if isinstance(kind, type) and issubclass(kind, IntEnum):
        return kind(value)
    return value
