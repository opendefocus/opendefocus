[![PyPI - Version](https://img.shields.io/pypi/v/opendefocus)](https://pypi.org/project/opendefocus/)
[![Python Versions](https://img.shields.io/pypi/pyversions/opendefocus)](https://pypi.org/project/opendefocus/)

# OpenDefocus for Python

[OpenDefocus](https://opendefocus.github.io/opendefocus) renders depth of field and lens bokeh on the GPU. This package renders NumPy images with it, from any Python script.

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
result = renderer.render(image, settings={"defocus": {"circle_of_confusion": {"size": 20.0}}})
```

`render` returns a new float32 array with the same shape and leaves the input unchanged. The GIL is released while the GPU renders.

- `image`: linear, premultiplied RGBA, shape `(height, width, 4)`, `float32`.
- `depth` (optional): shape `(height, width)`, `float32`. Passing it selects depth defocus mode; by default the depth is read as 1/Z, as from Nuke.
- `bokeh` (optional): an aperture image, shape `(height, width, channels)`, `float32`. Passing it selects the image filter.
- `settings` (optional): the settings to change, as a nested dict. Only the keys you give change; the rest keep their defaults.

`opendefocus.default_settings()` returns every setting with its default value, in the schema that `settings` takes. It is the same schema as the `--settings` JSON of the OpenDefocus command-line renderer. A key that does not exist, a value of the wrong type or an invalid setting raises `opendefocus.Error`, which names the cause. So does a failed render. Arrays of another dtype raise `TypeError`.

```python
settings = {
    "defocus": {"circle_of_confusion": {"size": 1.0, "max_size": 40.0, "focal_plane": 0.5}},
    "non_uniform": {"catseye": {"enable": True, "amount": 0.5}},
}
result = renderer.render(image, depth=depth, settings=settings)
```

## Building from source

Building needs Rust and `maturin`:

```bash
cd crates/opendefocus-python
maturin develop --release   # then: pytest test/python
```
