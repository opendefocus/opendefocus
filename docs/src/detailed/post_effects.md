# <i class="fa-solid fa-sun"></i> Post effects
The Post tab holds effects of the image the lens forms. They work on the defocused image, after the blur, in this order: water drops, wet lens, lateral chromatic aberration, diffusion, bloom, vignetting. [Water drops](./water_drops.md) and [Wet lens](./wet_lens.md) have pages of their own. Each is off by default, and a disabled effect costs nothing and leaves the output bit-identical.

---

## Lateral chromatic aberration
A lens images each colour at a slightly different magnification. Red and blue land a little closer to or farther from the lens centre than green, so colour fringes appear on edges, growing from nothing at the centre to the largest at the frame corner. It shows on sharp and blurred detail alike, which is why it is applied to the finished image. Green and alpha never move.

The shift of red at field height `h` (the distance from the lens centre over half the frame diagonal) is `amount * diagonal / 2 * h^gamma` pixels, outward; blue moves inward by the same. The lens centre is the same as for the other lens effects.

| Parameter | Default | Range | Meaning |
| --- | --- | --- | --- |
| Enable | off | | Turns the effect on. |
| Amount | 0.002 | -0.05 to 0.05 | Red-blue separation at the frame corner as a share of the frame diagonal. Negative swaps the sides. |
| Gamma | 1.0 | above 0 to 4 | Growth of the shift with the field height. 1 is linear, a pure magnification difference; higher values keep the centre cleaner and concentrate the fringes at the edge. |

The default separates red and blue by about 4 pixels at the corner of a 1080p frame. The image is resampled with a cubic filter so that sharp detail stays sharp. The result is limited to the range of the nearest texels, so highlights do not ring or go negative. Region and stripe renders match the full frame; the margin grows by the largest shift.

---

## Diffusion and bloom
A diffusion filter in front of the lens, or veiling glare inside it, scatters a share of the light by small angles. The scattered light forms a wide, soft halo around everything it lights, and more visibly around highlights. The halo does not depend on focus, so both effects work on the defocused image, after the blur.

Diffusion and bloom are independent effects. Diffusion runs first, then bloom.

---

## Diffusion
Diffusion scatters a share of **all** light into the halo: `out = (1 - amount) * image + amount * halo(image)`.

| Parameter | Default | Range | Meaning |
| --- | --- | --- | --- |
| Enable | off | | Turns the effect on. |
| Amount | 0.2 | 0 to 1 | Share of the light that scatters. |
| Size | 0.02 | 0 to 1 | Halo radius as a share of the frame width. |

## Bloom
Bloom scatters only the light above a threshold: `out = image - amount * H + amount * halo(H)`, where `H` is the part of the image above the threshold. The threshold is soft: it eases in over a knee of half the threshold on either side, so there is no hard edge where a gradient crosses it. The threshold is a luminance in linear scene units, so values above 1 select highlights of an HDR image.

| Parameter | Default | Range | Meaning |
| --- | --- | --- | --- |
| Enable | off | | Turns the effect on. |
| Amount | 0.1 | 0 to 1 | Share of the light above the threshold that scatters. |
| Size | 0.05 | 0 to 1 | Halo radius as a share of the frame width. |
| Threshold | 1.0 | 0 and up | Luminance above which light scatters. |

---

## Vignetting
A lens lets less light through to the corners of the frame than to the middle. Part of it is lost inside the barrel, whose rims cover the edge of the lens at an angle, and part because light that hits the sensor at an angle spreads out. Photographs therefore darken towards the corners, most of all wide open. CG renders usually do not, and look flat next to them.

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/vignetting_off.jpg" alt="Vignetting off">
  <img src="../assets/vignetting_on.jpg" alt="Vignetting on, amount 0.6">
</div>

With `h` the distance from the lens centre over half the frame diagonal, a pixel keeps `1 - amount * clamp((h - start) / (1 - start), 0, 1) ^ falloff` of its light.

| Parameter | Default | Range | Meaning |
| --- | --- | --- | --- |
| Enable | off | | Turns the effect on. |
| Amount | 0.4 | 0 to 1 | Share of the light that the corners lose: 0.5 is one stop, 0.75 two. |
| Start | 0 | 0 to below 1 | Distance from the lens centre at which it starts. 0 is the centre, 1 the corners. |
| Falloff | 2 | above 0 to 10 | How the light falls off. 1 is even, higher values keep the middle brighter. |

It runs last, because the light that diffusion and bloom scatter passes the same lens. It does not depend on what is in focus. [Catseye](./non_uniform/catseye.md) cuts the bokeh in the corners for the same reason, but keeps evenly lit areas as bright as they are: use both for the full look of a fast lens. A filmed plate already has the vignetting of its own lens.

---

## What to expect
- **Energy is conserved**, except by vignetting. The scattering moves light, it adds none: the RGB total of the frame stays the same, apart from light that would scatter beyond the frame edge.
- **Alpha does not scatter**, and values above 1 are not clamped. The image is premultiplied linear RGBA, as for the blur.
- **Size is a share of the frame width**, so a proxy or a region render looks the same as the full frame.
- **The halo is a sum of Gaussian-like levels** of growing radius with equal weight each, so it has a bright core and a long, smooth tail like real glare. It is built from a mip pyramid and costs a few milliseconds at 1080p.
- **Regions and stripes** render a margin around the requested region so that the halo of nearby light reaches it. Hosts that fetch source with the renderer's padding get this automatically. The margin is about four times the coarsest level, so a large size means a large margin.
- **Previews** of the focal plane and the bokeh shape do not scatter.

Python: `settings.post.lateral_chromatic_aberration`, `settings.post.diffusion`, `settings.post.bloom` and `settings.post.vignetting`. Command line: the same names in the `--settings` JSON, for example `{"post": {"diffusion": {"enable": true, "amount": 0.3}}}`.
