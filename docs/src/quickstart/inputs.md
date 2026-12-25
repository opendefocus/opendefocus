# <i class="fa-solid fa-box"></i> Inputs

The plugin has two inputs, optional **Bokeh**, **LensDirt** and **WaterMap** inputs, and a further optional input in hosts that provide a camera.

1. **Source**: the image you want to defocus. Only RGBA is processed; the plugin does not select layers or channels. The Source may be premultiplied or not: the plugin follows what the host reports about it, and takes it as premultiplied if the host reports nothing.
2. **Depth**: the depth map used in Depth mode. It can be RGBA or alpha, and the first channel is used. It must be connected in Depth mode and is not used in 2D mode.
3. **Bokeh** (optional): an image used as the bokeh shape when **Filter Type** is **Image**. It can be RGBA or alpha. The whole image is used at its own size, which does not have to match the Source. The longer side of the image spans the full blur, so crop the image to the bounds of the bokeh: padding around the shape makes the blur smaller. It must be connected when Image is selected, and is not read for the other filter types. Hosts that give an effect a single input cannot connect it, and cannot use the Image filter type.
4. **Camera** (optional): only shown in hosts that provide the Nuke camera extension. A connected camera supplies the focal length and filmback. See [<i class="fa-solid fa-video"></i> Camera Input](../detailed/camera_input.md).
5. **LensDirt** (optional): an image of the dirt on the lens for [<i class="fa-solid fa-hand-sparkles"></i> Lens dirt](../detailed/non_uniform/lens_dirt.md), RGBA or alpha, at any size. White is clean glass. It must be connected when Lens Dirt is enabled, and is not read otherwise.
6. **WaterMap** (optional): an image that places the [<i class="fa-solid fa-droplet"></i> Water drops](../detailed/water_drops.md#map), or is their height, RGBA or alpha. The first channel is used, and it lines up with the Source pixel by pixel. It must be connected when **Map** is not None, and is not read otherwise.

The output is float RGBA, premultiplied. Errors, such as a missing Depth input in Depth mode or a missing Bokeh input with the Image filter type, are written to the host's log.

> [!TIP]
> Do you have several images with their own depth, such as the layers of a CG render? Use **OpenDefocus Layered** instead, which has an image and a depth input for each. See [<i class="fa-solid fa-layer-group"></i> Merging render layers](../detailed/layers.md).

## Input encoding

A lens blurs light, so the blur needs an image whose values are proportional to light. Log and display encodings compress the highlights: blurred as they are, bright lights give dim, muddy bokeh.

When the Source is not linear, choose its curve under **Input Encoding** on the Defocus tab. The plugin converts the Source to linear light, renders, and gives the result back in the same encoding, so nothing changes for the nodes after it. **Linear** (default) converts nothing.

| Input Encoding | Use it for |
| --- | --- |
| Linear | Compositing hosts such as Nuke and Natron, which work in linear light |
| DaVinci Intermediate | A Resolve timeline in DaVinci Wide Gamut Intermediate |
| ARRI LogC3 (EI 800), ARRI LogC4, Sony S-Log3, RED Log3G10 | Camera footage that is still in its log curve |
| sRGB, Rec.709 (gamma 2.4) | Images and timelines that are already encoded for a display |

Only the curve is converted. Colour primaries, alpha, Depth and the images in Bokeh, LensDirt and WaterMap stay as they are. Footage that was clipped when it was encoded for a display has lost the brightness of its lights; [Highlight Boost](../detailed/highlight_boost.md) brings some of it back.

---
