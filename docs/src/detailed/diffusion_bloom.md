# <i class="fa-solid fa-sun"></i> Diffusion and bloom
A diffusion filter in front of the lens, or veiling glare inside it, scatters a share of the light by small angles. The scattered light forms a wide, soft halo around everything it lights, and more visibly around highlights. The halo does not depend on focus, so both effects work on the defocused image, after the blur.

The Post tab has two independent effects. Diffusion runs first, then bloom.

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

## What to expect
- **Energy is conserved.** The scattering moves light, it adds none: the RGB total of the frame stays the same, apart from light that would scatter beyond the frame edge.
- **Alpha does not scatter**, and values above 1 are not clamped. The image is premultiplied linear RGBA, as for the blur.
- **Size is a share of the frame width**, so a proxy or a region render looks the same as the full frame.
- **The halo is a sum of Gaussian-like levels** of growing radius with equal weight each, so it has a bright core and a long, smooth tail like real glare. It is built from a mip pyramid and costs a few milliseconds at 1080p.
- **Regions and stripes** render a margin around the requested region so that the halo of nearby light reaches it. Hosts that fetch source with the renderer's padding get this automatically. The margin is about four times the coarsest level, so a large size means a large margin.
- **Previews** of the focal plane and the bokeh shape do not scatter.

Python: `settings.post.diffusion` and `settings.post.bloom`. Command line: the same names in the `--settings` JSON, for example `{"post": {"diffusion": {"enable": true, "amount": 0.3}}}`.
