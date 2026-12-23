# <i class="fa-solid fa-box"></i> Inputs

The plugin has two inputs, an optional **Bokeh** input, and a further optional input in hosts that provide a camera.

1. **Source**: the image you want to defocus. Only RGBA is processed; the plugin does not select layers or channels. The Source may be premultiplied or not: the plugin follows what the host reports about it, and takes it as premultiplied if the host reports nothing.
2. **Depth**: the depth map used in Depth mode. It can be RGBA or alpha, and the first channel is used. It must be connected in Depth mode and is not used in 2D mode.
3. **Bokeh** (optional): an image used as the bokeh shape when **Filter Type** is **Image**. It can be RGBA or alpha. The whole image is used at its own size, which does not have to match the Source. The longer side of the image spans the full blur, so crop the image to the bounds of the bokeh: padding around the shape makes the blur smaller. It must be connected when Image is selected, and is not read for the other filter types. Hosts that give an effect a single input cannot connect it, and cannot use the Image filter type.
4. **Camera** (optional): only shown in hosts that provide the Nuke camera extension. A connected camera supplies the focal length and filmback. See [<i class="fa-solid fa-video"></i> Camera Input](../detailed/camera_input.md).

The output is float RGBA, premultiplied. Errors, such as a missing Depth input in Depth mode or a missing Bokeh input with the Image filter type, are written to the host's log.

---
