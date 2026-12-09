[![PyPI - Version](https://img.shields.io/pypi/v/opendefocus)](https://pypi.org/project/opendefocus/)
[![Python Versions](https://img.shields.io/pypi/pyversions/opendefocus)](https://pypi.org/project/opendefocus/)

# OpenDefocus for Python

[OpenDefocus](https://opendefocus.github.io/opendefocus) renders depth of field and lens bokeh on the GPU. This package renders NumPy images with it, from any Python script. The [Python guide](https://opendefocus.github.io/opendefocus/python.html) covers it in full, and the [user guide](https://opendefocus.github.io/opendefocus/user_guide.html) explains each effect.

```bash
pip install opendefocus
```

Prebuilt wheels are available for Linux, macOS and Windows. Rendering needs a GPU adapter: Metal on macOS, Vulkan on Linux and Windows.

## Usage

```python
import numpy as np
import opendefocus

renderer = opendefocus.Renderer()  # initializes the GPU once; reuse it for every render
print(renderer.device)             # for example "Apple M1 Max - Metal"

image = np.zeros((1080, 1920, 4), dtype=np.float32)  # linear, premultiplied RGBA
settings = opendefocus.Settings()
settings.defocus.circle_of_confusion.size = 20.0
result = renderer.render(image, settings=settings)
```

`render` returns a new float32 array with the same shape and leaves the input unchanged. The GIL is released while the GPU renders.

- `image`: linear, premultiplied RGBA, shape `(height, width, 4)`, `float32`.
- `depth` (optional): shape `(height, width)`, `float32`. Passing it selects depth defocus mode; by default the depth is read as 1/Z, as from Nuke.
- `bokeh` (optional): an aperture image, shape `(height, width, channels)`, `float32`. Passing it selects the image filter.

The lens effects are centred on the image.
- `settings` (optional): an `opendefocus.Settings`, or a nested dict of the settings to change. Keys a dict leaves out keep their defaults.

A key that does not exist, a value of the wrong type or an invalid setting raises `opendefocus.Error`, which names the cause. So does a failed render. Arrays of another dtype raise `TypeError`.

## Settings

`opendefocus.Settings` holds every setting, typed and with its default, as nested dataclasses. The enums and the nested classes are in `opendefocus.settings`, and each field's docstring gives its meaning, unit and range. Python renders use `render.farm_quality` (default Unified); `render.quality` applies only in a host's viewer.

```python
from opendefocus.settings import Catseye, Quality, Settings

settings = Settings()
settings.defocus.circle_of_confusion.focal_plane = 0.5
settings.non_uniform.catseye = Catseye(enable=True, amount=0.5)
settings.render.farm_quality = Quality.ACCURATE
result = renderer.render(image, depth=depth, settings=settings)
```

The settings convert to and from JSON with the same layout as the `--settings` JSON of the OpenDefocus command-line renderer. `from_dict` keeps the defaults for keys the dict leaves out, and raises `TypeError` for a key that does not exist:

```python
import json

with open("settings.json", "w") as file:
    json.dump(settings.to_dict(), file, indent=2)
with open("settings.json") as file:
    settings = Settings.from_dict(json.load(file))
```

`opendefocus.default_settings()` returns the renderer's own defaults as a dict.

## Building from source

Building needs Rust and `maturin`:

```bash
cd crates/opendefocus-python
maturin develop --release   # then: pytest test/python
```
