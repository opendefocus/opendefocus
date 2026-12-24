# <i class="fa-brands fa-python"></i> Python

The `opendefocus` Python package renders NumPy images with the same GPU renderer as the plugin. Use it in pipeline scripts, batch renders and notebooks.

```sh
pip install opendefocus
```

Wheels are available for Linux (x86_64, aarch64), macOS (Apple silicon, Intel) and Windows (x86_64), for Python 3.9 and newer. Rendering needs a GPU adapter: Metal on macOS, Vulkan on Linux and Windows.

---

## First render

```python
import numpy as np
import opendefocus

renderer = opendefocus.Renderer()  # initializes the GPU once
print(renderer.device)             # for example "Apple M1 Max - Metal"

image = np.zeros((1080, 1920, 4), dtype=np.float32)
image[540, 960] = 1.0              # one bright point

settings = opendefocus.Settings()
settings.defocus.circle_of_confusion.size = 20.0
result = renderer.render(image, settings=settings)
```

Create the `Renderer` once and reuse it: initializing the GPU takes longer than a render. `render` returns a new array and leaves the input unchanged. It releases the GIL while the GPU works, so other Python threads keep running.

---

## Inputs

| Argument | Shape | Notes |
| --- | --- | --- |
| `image` | `(height, width, 4)` | Linear, premultiplied RGBA. |
| `depth` | `(height, width)` | Optional. Selects Depth mode. Read as 1/Z by default, as from Nuke. |
| `bokeh` | `(height, width, channels)` | Optional. An aperture image; selects it as the bokeh shape. |
| `lens_dirt` | `(height, width, channels)` | Optional. An image of the dirt on the lens, white where it is clean; enables lens dirt. |
| `water_map` | `(height, width, channels)` | Optional. Where the water drops land, or their height, over the whole image; enables water drops. See [Map](./detailed/water_drops.md#map). |
| `settings` | | Optional. An `opendefocus.Settings`, or a dict with the keys to change. |

All arrays are `float32`; another dtype raises `TypeError`. Arrays in any memory order are accepted. Read images with any library that gives NumPy arrays, such as OpenImageIO, and convert them to linear, premultiplied `float32` first.

The lens effects are centred on the image.

---

## Settings

`opendefocus.Settings` holds every setting as nested dataclasses, with the renderer's defaults. Editors complete the fields, and type checkers check them. The nested classes and enums are in `opendefocus.settings`; each field's docstring gives its meaning, unit and range.

```python
from opendefocus.settings import Barndoors, Math, Quality, Settings

settings = Settings()
settings.defocus.circle_of_confusion.size = 10.0
settings.defocus.circle_of_confusion.max_size = 30.0
settings.defocus.circle_of_confusion.focal_plane = 0.4
settings.defocus.circle_of_confusion.math = Math.ONE_DIVIDED_BY_Z
settings.non_uniform.barndoors = Barndoors(enable=True, top=60.0)
settings.render.farm_quality = Quality.ACCURATE

result = renderer.render(image, depth=depth, settings=settings)
```

> [!NOTE]
> Set the quality with `render.farm_quality`. Python renders run without a host GUI, so they use the farm quality, which defaults to Unified. `render.quality` is the quality in a host's viewer.

### Plugin parameters

The [user guide](./user_guide.md) names the plugin parameters. These are the matching settings:

| Parameter | Setting |
| --- | --- |
| View | `render.result_mode`, `render.bokeh_grid_in_front` |
| Defocus Mode | Set by passing `depth` |
| Size, Max Size | `defocus.circle_of_confusion.size`, `.max_size` |
| Focal Plane, Protect | `defocus.circle_of_confusion.focal_plane`, `.protect` |
| Math: Real, 1/Z | `defocus.circle_of_confusion.math` |
| Math: Direct | `defocus.use_direct_math = True` |
| Size Multiplier | `defocus.size_multiplier` |
| Highlight Boost | `defocus.highlight_boost` |
| Iris | `defocus.iris` |
| Quality | `render.farm_quality` |
| Use Camera | `defocus.circle_of_confusion.camera_data = CameraData(...)` |
| Focal Length, F-Stop, Filmback, World Unit | fields of `CameraData` |
| Camera Max Size | `defocus.camera_max_size` |
| Bokeh: Simple | `render.filter.mode = FilterMode.SIMPLE` (default) |
| Bokeh: Disc, Blade | `render.filter.mode = FilterMode.BOKEH_CREATOR` and `bokeh.filter_type` |
| Bokeh shape (radius, ring, blades, noise, onion rings, …) | fields of `bokeh` |
| Catseye, Barndoors, Astigmatism, Axial Aberration, Spherical Aberration, Coma, Shimmer, Lens Dirt, Field Curvature, Focus Tilt | `non_uniform.catseye`, `.barndoors`, `.astigmatism`, `.axial_aberration`, `.spherical_aberration`, `.coma`, `.shimmer`, `.lens_dirt`, `.field_curvature`, `.focus_tilt` |
| Inverse Foreground, Eclipsed Bokeh | `non_uniform.inverse_foreground`, `.eclipsed_bokeh` |
| Water Drops: Automatic Blur, Distance, Blur | `post.water_drops.auto_blur`, `.distance`, `.blur` |
| Water Drops, Wet Lens, Lateral Chromatic Aberration, Diffusion, Bloom, Vignetting | `post.water_drops`, `post.wet_lens`, `post.lateral_chromatic_aberration`, `post.diffusion`, `post.bloom`, `post.vignetting` |

For example, a camera at f/2.8 with depth in centimetres, focused at 250 cm:

```python
from opendefocus.settings import CameraData, Math, Settings, WorldUnit

settings = Settings()
coc = settings.defocus.circle_of_confusion
coc.math = Math.REAL
coc.focal_plane = 250.0
coc.camera_data = CameraData(focal_length=35.0, f_stop=2.8, world_unit=WorldUnit.CM)
settings.defocus.camera_max_size = 40.0
```

### JSON

Settings convert to and from JSON with the layout of the command-line renderer's `--settings` file, so one file serves both:

```python
import json

with open("shot_010.json", "w") as file:
    json.dump(settings.to_dict(), file, indent=2)

with open("shot_010.json") as file:
    settings = Settings.from_dict(json.load(file))
```

`from_dict` keeps the defaults for keys the file leaves out, so a file only needs the settings that differ. A key that does not exist raises `TypeError`.

`render` also takes such a dict directly:

```python
result = renderer.render(image, settings={"defocus": {"circle_of_confusion": {"size": 20.0}}})
```

`opendefocus.default_settings()` returns the renderer's defaults as a dict.

---

## Errors

`render` raises `opendefocus.Error` with the cause when a setting is unknown or invalid, an input does not match the image size, or the render fails. `Renderer()` raises it when no GPU adapter can be initialized.

---

## Building from source

Building needs Rust and [maturin](https://www.maturin.rs):

```sh
cd crates/opendefocus-python
maturin develop --release
pytest test/python
```
