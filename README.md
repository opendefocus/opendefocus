<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce) and (max-width: 768px)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header_mobile.png">
    <source media="(prefers-reduced-motion: reduce)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header.png">
    <source media="(max-width: 768px)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header_mobile.avif">
    <img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header.avif" alt="OpenDefocus: a wizard on a pier in a thunderstorm, with the focus moving from the logo to the wizard and to the village behind" style="width: 100%;">
  </picture>
</p>

<h3 align="center">Lens-accurate defocus for images and VFX, rendered on the GPU</h3>

<p align="center">
  <a href="https://opendefocus.github.io/opendefocus/download.html"><b>Download</b></a> •
  <a href="https://opendefocus.github.io/opendefocus/demo/"><b>Try it in the browser</b></a> •
  <a href="https://opendefocus.github.io/opendefocus/user_guide.html">User guide</a> •
  <a href="https://opendefocus.github.io/opendefocus/hosts.html">Nuke, Natron and Resolve</a> •
  <a href="https://github.com/opendefocus/opendefocus/blob/main/CHANGELOG.md">Changelog</a>
</p>

<p align="center">
    <a href="https://crates.io/crates/opendefocus"><img src="https://img.shields.io/crates/l/opendefocus" alt="License" /></a>
    <a href="https://crates.io/crates/opendefocus"><img src="https://img.shields.io/crates/v/opendefocus" alt="Version" /></a>
    <a href="https://pypi.org/project/opendefocus/"><img src="https://img.shields.io/pypi/v/opendefocus" alt="PyPI" /></a>
    <a href="https://github.com/opendefocus/opendefocus/actions/workflows/test.yaml"><img src="https://github.com/opendefocus/opendefocus/actions/workflows/test.yaml/badge.svg" alt="Tests" /></a>
</p>

OpenDefocus blurs an image the way a camera lens does. Give it an image and, if you have one, a depth pass or the camera's settings, and it renders the out-of-focus parts with the bokeh and the lens character you choose. It is free and open source, and comes as an OpenFX plugin (for hosts such as Nuke, Natron and DaVinci Resolve), a command-line tool, a viewer, and a Rust and Python library.

## Before and after

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/before_after.png">
  <img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/before_after.avif" alt="A line sweeps over a wizard on a pier: on its left the 3D render, sharp everywhere, on its right the same frame with the background out of focus and rain on the lens" width="100%">
</picture>

A 3D render without and with OpenDefocus. Besides the colour grading and the falling rain, everything here and in the film above is OpenDefocus: the focus, the bokeh, the water on the lens, the colour fringes and the glow. No layers were used: each frame is one flat image with its depth, and OpenDefocus fills in what the blurred foreground hides. You can [render the film yourself](https://opendefocus.github.io/opendefocus/developer/header_film.html).

## Features

* **2D or depth based.** Blur the whole image by one amount, or per pixel from a depth pass (1/Z, real depth or a direct blur size).
* **Camera data.** Set focal length, f-stop and filmback, or connect a camera, to match a real lens.
* **Bokeh shapes.** Build one from blades, rotation and softness, or use any image.
* **One render for preview and final frames.** Unified is exact where the eye sees it and fast elsewhere; Accurate is exact everywhere, for reference.
* **Made for compositing.** HDR values and premultiplied alpha are kept, and the plugin renders only the region the host asks for.

## Lens effects

No real lens is perfect, and these imperfections make a render feel photographed. Each effect is optional and works with every bokeh shape.

<table>
  <tr>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/wet_lens.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/wet_lens_wizard.jpg" alt="A flash of lightning flares over the water on the lens"></a></td>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/water_drops.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/water_drops_on.jpg" alt="Drops on the glass in front of blurred lamps"></a></td>
  </tr>
  <tr>
    <td align="center"><sub>Wet lens</sub></td>
    <td align="center"><sub>Water drops</sub></td>
  </tr>
  <tr>
    <td colspan="2"><a href="https://opendefocus.github.io/opendefocus/detailed/layers.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/layers_night.jpg" alt="A wizard in focus, lamps far away, and a blurred branch whose leaves show in the lamps behind it" width="100%"></a></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><sub>Layers: the leaves of a blurred branch show in the lamps behind it</sub></td>
  </tr>
  <tr>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/lens_presets.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/lens_preset_soap_bubble.jpg" alt="Lights with bright rims behind a wizard"></a></td>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/lens_presets.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/lens_preset_swirl.jpg" alt="Lights that swirl around the centre of the picture"></a></td>
  </tr>
  <tr>
    <td align="center"><sub>Lens preset: soap bubble</sub></td>
    <td align="center"><sub>Lens preset: swirl</sub></td>
  </tr>
  <tr>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/non_uniform/shimmer.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/lanterns_shimmer.jpg" alt="Lanterns with fine, coloured bands inside their discs"></a></td>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/non_uniform/axial_aberration.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/lanterns_axial_aberration.jpg" alt="A string of lanterns from close to the camera to far away: red rims in front of the focus, blue and green ones behind it"></a></td>
  </tr>
  <tr>
    <td align="center"><sub>Shimmer</sub></td>
    <td align="center"><sub>Axial aberration: the colours swap in front of the focus</sub></td>
  </tr>
  <tr>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/non_uniform/eclipsed_bokeh.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/eclipsed_bokeh_on.jpg" alt="Reeds that show as sharp shapes in the discs of the lights behind them"></a></td>
    <td width="50%"><a href="https://opendefocus.github.io/opendefocus/detailed/non_uniform/catseye.html"><img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/docs/src/assets/lanterns_catseye.jpg" alt="Lanterns behind a wizard, cut to cat eyes towards the edges"></a></td>
  </tr>
  <tr>
    <td align="center"><sub>Eclipsed bokeh: the reeds cut into the lights</sub></td>
    <td align="center"><sub>Catseye</sub></td>
  </tr>
</table>

* **Whole lenses:** [presets](https://opendefocus.github.io/opendefocus/detailed/lens_presets.html) set many effects at once, inspired by lenses used on films.
* **Shape of the bokeh:** [catseye](https://opendefocus.github.io/opendefocus/detailed/non_uniform/catseye.html), [barndoors](https://opendefocus.github.io/opendefocus/detailed/non_uniform/barndoors.html), [astigmatism](https://opendefocus.github.io/opendefocus/detailed/non_uniform/astigmatism.html), [coma](https://opendefocus.github.io/opendefocus/detailed/non_uniform/coma.html), [eclipsed bokeh](https://opendefocus.github.io/opendefocus/detailed/non_uniform/eclipsed_bokeh.html) behind blurred objects.
* **Look inside the bokeh:** [spherical aberration](https://opendefocus.github.io/opendefocus/detailed/non_uniform/spherical_aberration.html), [onion rings and noise](https://opendefocus.github.io/opendefocus/detailed/bokeh.html), [shimmer](https://opendefocus.github.io/opendefocus/detailed/non_uniform/shimmer.html), [lens dirt](https://opendefocus.github.io/opendefocus/detailed/non_uniform/lens_dirt.html), [highlight boost](https://opendefocus.github.io/opendefocus/detailed/highlight_boost.html).
* **Colour:** [axial aberration](https://opendefocus.github.io/opendefocus/detailed/non_uniform/axial_aberration.html) in front of and behind the focus, and [lateral aberration](https://opendefocus.github.io/opendefocus/detailed/post_effects.html) towards the edges of the frame.
* **Layers:** up to eight images [defocused together](https://opendefocus.github.io/opendefocus/detailed/layers.html), so a blurred foreground cuts its shape into the lights behind it.
* **Plane of focus:** [field curvature](https://opendefocus.github.io/opendefocus/detailed/non_uniform/field_curvature.html) and [focus tilt](https://opendefocus.github.io/opendefocus/detailed/non_uniform/focus_tilt.html).
* **Glass and light:** [water drops](https://opendefocus.github.io/opendefocus/detailed/water_drops.html), [a wet lens](https://opendefocus.github.io/opendefocus/detailed/wet_lens.html), [diffusion, bloom and vignetting](https://opendefocus.github.io/opendefocus/detailed/post_effects.html).

## Install

Download the installer for Linux, macOS or Windows from the [download page](https://opendefocus.github.io/opendefocus/download.html) and restart your host. The plugin needs a GPU. The [Nuke, Natron and Resolve guide](https://opendefocus.github.io/opendefocus/hosts.html) shows where to find it and how to connect a depth pass, and the [quickstart](https://opendefocus.github.io/opendefocus/quickstart/index.html) explains the options.

## How it works

Every pixel gets a blur size (its circle of confusion) from the depth pass or the camera. Pixels in front of the focus plane and pixels behind it are kept in separate layers, so a blurred foreground can spread over the sharp area behind it, and the background behind it stays filled in.

The blur itself is a gather: each output pixel adds up the light of every source pixel whose bokeh reaches it, weighted by the bokeh shape and the lens effects at that position. Accurate adds up every source pixel. To do that quickly it keeps the layers in trees of region sums, so a region that lies entirely inside a bokeh is added in one step and only its edges are read pixel by pixel. Unified, the default, samples at half resolution, draws bright highlights separately and restores the detail of in-focus pixels; at occlusion edges, around in-focus areas and where the blur is small it adds up every source pixel like Accurate. Finally the near layer is laid over the far one.

```mermaid
flowchart LR
    image[Image] --> coc
    depth[Depth pass or camera] --> coc[Blur size per pixel]
    coc --> layers[Near and far layers]
    bokeh[Bokeh shape and lens effects] --> gather
    layers --> gather{{Gather}}
    gather -->|Accurate| exact[Every source pixel, summed through region trees]
    gather -->|Unified| fast[Half resolution samples, highlights and focus detail restored, exact at edges]
    exact --> composite[Near layer over far layer]
    fast --> composite
    composite --> result[Result]
```

[ARCHITECTURE.md](https://github.com/opendefocus/opendefocus/blob/main/ARCHITECTURE.md) describes the renderer in detail.

## Use it as a Rust library

```sh
cargo add opendefocus
```

```rust no_run
use anyhow::Result;
use image::{DynamicImage, Rgba32FImage};
use image_ndarray::prelude::ImageArray;
use opendefocus::OpenDefocusRenderer;
use opendefocus::datamodel::Settings;

#[tokio::main]
async fn main() -> Result<()> {
    let mut settings = Settings::default();
    // set the defocus size in pixel radius, you can change whatever you want
    settings.defocus.circle_of_confusion.size = 25.0;

    // initialize a new renderer, this contains the runner instance (wgpu for example)
    // its fine to throw away if you only use one image, else its good to reuse to prevent initializing all the time
    let renderer = OpenDefocusRenderer::new(&mut settings).await?;

    // load an example image
    let image = image::load_from_memory(include_bytes!("../../../examples/simple/toad.png"))?.to_rgba32f();
    let mut array = image.to_ndarray();

    // then here we actually render
    renderer
        .render(settings, array.view_mut(), None, None)
        .await?;

    // just some loading to the image crate once again after rendering and storing it
    let image: Rgba32FImage = Rgba32FImage::from_ndarray(array)?;
    let image = DynamicImage::from(image).to_rgba8();
    image.save("./result.png")?;
    Ok(())
}

```

All settings are listed in the [API documentation](https://docs.rs/opendefocus/latest/opendefocus/datamodel/index.html). The library works on `f32` RGBA images.

## Use it in Python

```sh
pip install opendefocus
```

```python
import numpy as np
import opendefocus

renderer = opendefocus.Renderer()  # initializes the GPU once; reuse it

image = np.zeros((1080, 1920, 4), dtype=np.float32)  # linear, premultiplied RGBA
image[540, 960] = 1.0

settings = opendefocus.Settings()
settings.defocus.circle_of_confusion.size = 20.0
result = renderer.render(image, settings=settings)
```

Pass `depth=` for per-pixel blur and `bokeh=` for an aperture image. The settings are typed dataclasses that also read and write the command-line renderer's JSON. The [Python guide](https://opendefocus.github.io/opendefocus/python.html) covers the inputs, the settings and which setting each plugin parameter maps to.

## Crates

| Crate | What it is |
| --- | --- |
| [opendefocus](crates/opendefocus) | The library |
| [opendefocus-ofx](crates/opendefocus-ofx) | OpenFX plugin |
| [opendefocus-cli](crates/opendefocus-cli) | Command-line renderer |
| [opendefocus-ui](crates/opendefocus-ui) | Image viewer, native and in the browser |
| [opendefocus-update](crates/opendefocus-update) | Looks for a newer release |
| [opendefocus-python](crates/opendefocus-python) | The `opendefocus` Python package |
| [circle-of-confusion](crates/circle-of-confusion) | Blur size from depth and camera data, also for Python |
| [bokeh-creator](crates/bokeh-creator) | Bokeh shape generator |
| [image-ndarray](crates/image-ndarray) | Conversions between `image` buffers and `ndarray` |

## Build

Install stable [Rust](https://rustup.rs/) 1.95 or newer, then:

```sh
cargo xtask --bundle-ofx      # OpenFX plugin, OpenDefocus.ofx.bundle
cargo xtask --compile --cli   # command-line renderer
cargo xtask ui                # build and open the viewer
```

The [building guide](https://opendefocus.github.io/opendefocus/developer/building.html) covers installers, the browser viewer and the other tools. To contribute, read [CONTRIBUTING.md](https://github.com/opendefocus/opendefocus/blob/main/CONTRIBUTING.md); coding agents start at [AGENTS.md](https://github.com/opendefocus/opendefocus/blob/main/AGENTS.md).

## Get involved

The best way to support OpenDefocus is to help make it better:

* **[Open an issue](https://github.com/opendefocus/opendefocus/issues/new/choose)** when something looks wrong, or when you miss an effect or a control on your shots. You do not have to write code for that, and pictures help a lot.
* **Tell us how it works in your host**, also when all is well: [Nuke](https://github.com/opendefocus/opendefocus/issues/504), [Natron](https://github.com/opendefocus/opendefocus/issues/505), [DaVinci Resolve](https://github.com/opendefocus/opendefocus/issues/506) or [another OpenFX host](https://github.com/opendefocus/opendefocus/issues/507). We cannot test every version and system ourselves.
* **Open a pull request.** Fixes, features, documentation and example pictures are welcome, small ones too. [CONTRIBUTING.md](https://github.com/opendefocus/opendefocus/blob/main/CONTRIBUTING.md) explains how to start.

A star helps others find it:

<a href="https://github.com/opendefocus/opendefocus/stargazers">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=opendefocus/opendefocus&type=Date&theme=dark">
    <img src="https://api.star-history.com/svg?repos=opendefocus/opendefocus&type=Date" alt="Stars of OpenDefocus on GitHub over time" width="600">
  </picture>
</a>

## Thanks

The logo is by [Welmoed Boersma](https://www.instagram.com/welmaakt/).

## License

[EUPL-1.2](https://github.com/opendefocus/opendefocus/blob/main/LICENSE).

## Trademarks

OpenDefocus is an independent open source project. It is not affiliated with, sponsored by or endorsed by any company named here. Nuke is a trademark of The Foundry Visionmongers Ltd. and DaVinci Resolve is a trademark of Blackmagic Design Pty Ltd. All other product and company names are trademarks of their owners, and only say what OpenDefocus works with or what inspired a look.
