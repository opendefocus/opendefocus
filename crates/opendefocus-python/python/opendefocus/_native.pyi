"""Native part of the `opendefocus` package: the renderer, the default settings and the error."""

from typing import Any

import numpy as np
import numpy.typing as npt

from opendefocus.settings import Settings

class Error(Exception):
    """Raised when the renderer cannot start, the settings are invalid or a render fails."""

class Renderer:
    """GPU renderer for image arrays.

    Creating it initializes the GPU, which takes longer than a render, so create one and
    reuse it. The GIL is released while it initializes.

    Raises:
        Error: When no GPU adapter or device can be initialized.
    """

    def __init__(self) -> None:
        """Initializes the GPU device, without holding the GIL.

        Raises:
            Error: When no GPU adapter or device can be initialized.
        """

    @property
    def device(self) -> str:
        """Name and backend of the GPU adapter the renderer uses, such as "Apple M1 Max - Metal"."""

    def render(
        self,
        image: npt.NDArray[np.float32],
        depth: npt.NDArray[np.float32] | None = None,
        bokeh: npt.NDArray[np.float32] | None = None,
        settings: Settings | dict[str, Any] | None = None,
        lens_dirt: npt.NDArray[np.float32] | None = None,
        water_map: npt.NDArray[np.float32] | None = None,
    ) -> npt.NDArray[np.float32]:
        """Renders `image` and returns the result as a new array.

        The input is not changed. The GIL is released while the GPU renders, and the lens
        effects are centred on the image unless `settings` names a centre.

        Args:
            image: Linear, premultiplied RGBA, `float32` with shape (height, width, 4).
            depth: Depth map, `float32` with shape (height, width). Selects depth mode.
            bokeh: Aperture image, `float32` with shape (height, width, channels). Selects
                it as the bokeh shape.
            settings: An `opendefocus.Settings`, or a dict with the settings to change in
                the layout of `default_settings`.
            lens_dirt: Image of the dirt on the lens, `float32` with shape (height, width,
                channels), white where the glass is clean. Enables lens dirt.
            water_map: Map of the water drops, `float32` with shape (height, width, channels),
                over the whole image; the first channel counts. Enables water drops. It decides
                where they lie, unless `settings.post.water_drops.map` makes it their height.

        Returns:
            The rendered image, `float32` with the shape of `image`.

        Raises:
            Error: When a setting is unknown or invalid, an input does not match the
                image, or the render fails.
            TypeError: When an array is not `float32` or has the wrong number of
                dimensions.
        """

def default_settings() -> dict[str, Any]:
    """Returns the renderer's default settings.

    Returns:
        Every setting with its default, as a nested dict in the layout that
        `Renderer.render` and `Settings.from_dict` take.

    Raises:
        Error: When the settings cannot be serialized.
    """
