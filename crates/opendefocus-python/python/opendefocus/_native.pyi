from typing import Any

import numpy as np
import numpy.typing as npt

class Error(Exception): ...

class Renderer:
    def __init__(self) -> None: ...
    @property
    def device(self) -> str: ...
    def render(
        self,
        image: npt.NDArray[np.float32],
        depth: npt.NDArray[np.float32] | None = None,
        bokeh: npt.NDArray[np.float32] | None = None,
        settings: dict[str, Any] | None = None,
    ) -> npt.NDArray[np.float32]: ...

def default_settings() -> dict[str, Any]: ...
