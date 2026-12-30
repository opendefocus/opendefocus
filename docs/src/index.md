<div class="hero">
  <picture>
    <source media="(prefers-reduced-motion: reduce) and (max-width: 768px)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header_mobile.png">
    <source media="(prefers-reduced-motion: reduce)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header.png">
    <source media="(max-width: 768px)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header_mobile.avif">
    <img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header.avif" alt="OpenDefocus: a wizard on a pier in a thunderstorm, with the focus moving from the logo to the wizard and to the village behind">
  </picture>
  <h1>Lens-accurate defocus,<br>rendered on the GPU</h1>
  <p class="lead">OpenDefocus blurs an image the way a camera lens does, from a depth pass or the camera's settings. Free and open source, for Nuke, Natron, DaVinci Resolve, Python and Rust.</p>
  <div class="buttons">
    <a class="button primary" href="./download.md"><i class="fa-solid fa-download"></i> Download</a>
    <a class="button" href="./quickstart/index.md"><i class="fa-solid fa-rocket"></i> Quickstart</a>
    <a class="button" href="./demo/"><i class="fa-solid fa-wand-magic-sparkles"></i> Try it in the browser</a>
  </div>
</div>

## Before and after

Drag the handle to compare a sharp 3D render (left) with the same frame through OpenDefocus (right): defocus, bokeh, colour fringes and glow.

<div class="compare" data-before="Sharp render" data-after="OpenDefocus">
  <img src="./assets/rain_before.jpg" alt="A sharp render of a wizard on a pier in the rain, with lightning">
  <img src="./assets/rain_after.jpg" alt="The same frame with the town and lamps out of focus">
</div>

## Start here

<div class="cards">
  <a class="card" href="./installation.md"><i class="fa-solid fa-box-open"></i><strong>Install</strong><span>Installers for Linux, macOS and Windows. The plugin needs a GPU.</span></a>
  <a class="card" href="./hosts.md"><i class="fa-solid fa-plug"></i><strong>Nuke, Natron and Resolve</strong><span>Where to find the plugin and how to connect a depth pass.</span></a>
  <a class="card" href="./quickstart/index.md"><i class="fa-solid fa-rocket"></i><strong>Quickstart</strong><span>Every tab and option, enough to make pretty images fast.</span></a>
  <a class="card" href="./python.md"><i class="fa-brands fa-python"></i><strong>Python</strong><span>Defocus NumPy arrays with the <code>opendefocus</code> package.</span></a>
</div>

## Lens effects

No real lens is perfect, and these imperfections make a render feel photographed. Each effect is optional and works with every bokeh shape.

<div class="cards wide">
  <a class="card" href="./detailed/wet_lens.md"><img src="./assets/wet_lens_wizard.jpg" alt="A flash of lightning flares over the water on the lens" loading="lazy"><strong>Wet lens</strong><span>Lightning flares over the water on the glass.</span></a>
  <a class="card" href="./detailed/layers.md"><img src="./assets/layers_night.jpg" alt="A wizard in focus, lamps far away, and a blurred branch whose leaves show in the lamps behind it" loading="lazy"><strong>Render layers</strong><span>The leaves of a blurred branch show in the lamps behind it.</span></a>
  <a class="card" href="./detailed/lens_presets.md"><img src="./assets/lens_preset_swirl.jpg" alt="Lights that swirl around the centre of the picture" loading="lazy"><strong>Lens presets</strong><span>Whole lenses at once, inspired by lenses used on films.</span></a>
  <a class="card" href="./detailed/non_uniform/axial_aberration.md"><img src="./assets/lanterns_axial_aberration.jpg" alt="A string of lanterns: red rims in front of the focus, blue and green ones behind it" loading="lazy"><strong>Axial aberration</strong><span>The colours swap in front of and behind the focus.</span></a>
  <a class="card" href="./detailed/non_uniform/eclipsed_bokeh.md"><img src="./assets/eclipsed_bokeh_on.jpg" alt="Reeds that show as sharp shapes in the discs of the lights behind them" loading="lazy"><strong>Eclipsed bokeh</strong><span>Blurred reeds cut their shape into the lights.</span></a>
  <a class="card" href="./detailed/non_uniform/catseye.md"><img src="./assets/lanterns_catseye.jpg" alt="Lanterns behind a wizard, cut to cat eyes towards the edges" loading="lazy"><strong>Catseye</strong><span>Discs cut to cat eyes towards the edges of the frame.</span></a>
</div>

See [all non uniform effects](./detailed/non_uniform/index.md), and [diffusion, bloom, vignetting and lateral aberration](./detailed/post_effects.md).

## Features

* **2D or depth based.** Blur the whole image by one amount, or per pixel from a depth pass (1/Z, real depth or a direct blur size).
* **Camera data.** Set focal length, f-stop and filmback, or [connect a camera](./detailed/camera_input.md), to match a real lens.
* **Bokeh shapes.** [Build one](./detailed/bokeh.md) from blades, rotation and softness, or use any image.
* **One render for preview and final frames.** Unified is exact where the eye sees it and fast elsewhere; Accurate is exact everywhere, for reference.
* **Made for compositing.** HDR values and premultiplied alpha are kept, and the plugin renders only the region the host asks for.
* **Open.** Written in Rust with WGSL shaders through WGPU, with an [open API](https://docs.rs/opendefocus) to build into your own application.

It is free, and you can help make it better: [get involved](./get_involved.md).

<p class="credit">Logo thanks to <a href="https://www.instagram.com/welmaakt/">Welmoed Boersma</a></p>
