# <i class="fa-solid fa-plug"></i> Nuke, Natron and DaVinci Resolve

OpenDefocus runs as an OpenFX plugin, so any host that loads OpenFX can use it. This page shows how to install it and use it in **Nuke**, **Natron** and **DaVinci Resolve**.

| | <i class="fa-solid fa-diagram-project"></i> Nuke | <i class="fa-solid fa-circle-nodes"></i> Natron | <i class="fa-solid fa-film"></i> DaVinci Resolve |
| --- | --- | --- | --- |
| Best for | Compositing with a separate **Depth** input and a **Camera** | Compositing with a separate **Depth** input | Grading and editing: the effect on a clip |
| Defocus modes | 2D and Depth | 2D and Depth | 2D (Depth needs a second input, see [below](#depth-in-resolve)) |
| Where it appears | Node menu, **OpenDefocus** | Node menu, **OpenDefocus** | Effects, **Open FX > OpenDefocus** |
| Checked on | Not run yet | Natron 2.6 alpha, macOS arm64 | Resolve Free 21.1.1, macOS arm64 |
| How does it work for you? | [Tell us](https://github.com/opendefocus/opendefocus/issues/504) | [Tell us](https://github.com/opendefocus/opendefocus/issues/505) | [Tell us](https://github.com/opendefocus/opendefocus/issues/506) |

> [!NOTE]
> Only these combinations have been run. Nuke, Linux, Windows, Resolve Studio and other versions should work, but are untested. Please tell us how it goes in the last row of the table. Nuke Indie loads OpenFX plugins [since 12.2v3](https://www.foundry.com/products/nuke-family/nuke-indie/faq); Nuke Non-Commercial does not.
>
> For any other OpenFX host, [tell us here](https://github.com/opendefocus/opendefocus/issues/507).

---

## <i class="fa-solid fa-download"></i> Install

Install OpenDefocus from the [latest release](https://github.com/opendefocus/opendefocus/releases/latest), as described in [Installation](./installation.md), then **restart the host**. A host that is already running does not see a new plugin.

To install by hand, copy `OpenDefocus.ofx.bundle` into the OpenFX folder of your system:

| System | Folder |
| --- | --- |
| macOS | `/Library/OFX/Plugins` |
| Windows | `%CommonProgramFiles%\OFX\Plugins` |
| Linux | `/usr/OFX/Plugins` |

> [!IMPORTANT]
> The plugin renders on the GPU (through WGPU). The machine needs a GPU, or on Linux a software Vulkan driver such as Mesa lavapipe.

---

## <i class="fa-solid fa-diagram-project"></i> Nuke

OpenDefocus appears in the node menu under **OpenDefocus**, or press `Tab` in the node graph and type its name.

1. Connect your image to **Source**.
2. Connect the depth map to **Depth**. The plugin reads the first channel of RGBA and does not select layers, so for a depth in the `depth` layer put a **Shuffle** before this input that copies `depth.Z` to `rgba.red`.
3. On the **Defocus** tab set **Defocus Mode** to **Depth**.
4. Set **Math** to what your depth map contains: **1/Z** for the depth of Nuke's own ScanlineRender. Set **Focal Plane** to the value that should stay sharp. See [Depth math](./detailed/depth_math.md) and [Focal plane](./detailed/focal_plane_setup.md).

Nuke is the one host with a **Camera** input: connect the camera of the shot, and it gives the focal length and filmback. See [Camera input](./detailed/camera_input.md).

---

## <i class="fa-solid fa-circle-nodes"></i> Natron

OpenDefocus appears in the node menu under **OpenDefocus**. To try it without installing system-wide, start Natron with the folder that contains the bundle:

```sh
OFX_PLUGIN_PATH=/path/to/folder-with-bundle /path/to/Natron
```

### Depth defocus in four steps

![OpenDefocus in Natron: Source and Depth inputs, the viewer, and the Defocus tab](./assets/natron_depth.jpg)

1. Create the node and connect your image to **Source** (input 0).
2. Connect the depth map to **Depth** (input 1).
3. On the **Defocus** tab set **Defocus Mode** to **Depth**.
4. Set **Math** to what your depth map contains, and **Focal Plane** to the value that should stay sharp. See [Depth math](./detailed/depth_math.md) and [Focal plane](./detailed/focal_plane_setup.md).

The Depth image does not have to match the Source. Where it is smaller or offset, the missing pixels read as zero depth. Zero is sharp with **Direct** math but infinitely far with **1/Z**, so cover the whole Source when it matters.

The screenshot uses the bundled occlusion scene: a depth map with **Math** set to **Direct**, where each depth value is already a blur size in pixels.

From Python:

```python
node = app1.createNode("org.opendefocus.OpenDefocus")
node.connectInput(0, source)
node.connectInput(1, depth)
node.getParam("defocusMode").setValue(1)   # 1 = Depth
```

The second plugin, **OpenDefocusLayered** (`org.opendefocus.OpenDefocusLayered`), takes up to eight images with their depth. Inputs 0 and 1 are the image and depth map of the layer at the back, 2 and 3 those of the next one, and so on. See [Merging render layers](./detailed/layers.md).

When you write the result, set the Write node to **32-bit float**. The default is half float.

---

## <i class="fa-solid fa-key"></i> Keyframes

Every number can be animated with the keyframes of your host. To pull focus, set a key on **Focal Plane** where the shot starts, go to the frame where the focus should arrive, and set it to the depth of the new subject. **Size**, **F-Stop** and the amounts of the lens effects animate the same way. Switches and drop-down lists have one value for the whole clip.

---

## <i class="fa-solid fa-film"></i> DaVinci Resolve

After a restart, the effect is in the Effects library under **Open FX > OpenDefocus**. Drag it onto a clip on the Edit or Color page.

![OpenDefocus in the Resolve Effects library, applied to a clip, with its parameters in the Inspector](./assets/resolve_effect.jpg)

1. Drop **OpenDefocus** on the clip (or on a node).
2. Open the clip's **Inspector > Effects > Open FX** tab. The parameters are the same as everywhere else, in four groups: Defocus, Camera, Bokeh and Non-Uniform.
3. Set **Size** and **Max Size**. In the default **2D** mode the whole image is blurred by that size, and no depth map is needed.
4. Set **Input Encoding** to the gamma of the image that reaches the effect: usually that of the timeline, such as **DaVinci Intermediate** or **Rec.709 (gamma 2.4)**, or the log curve of the camera when nothing has converted the clip yet. Without it, lights give dim bokeh. See [Input encoding](./quickstart/inputs.md#input-encoding).
5. Turn on Non-Uniform effects such as Catseye when you want a lens look. They centre on the middle of the frame.

> [!TIP]
> Resolve shows the generic effect icon for OpenDefocus. Resolve refuses the plugin's icon property, so the icon cannot be changed from the plugin.

### Depth in Resolve

On the Edit and Color pages an effect only gets the clip it sits on, so there is no place to connect a depth map. Use **2D** mode there.

Depth mode needs a second input. Whether and where Resolve offers one for OpenFX (for example in the Fusion page) has **not been tested** with OpenDefocus. If you try it, connect the depth map to the second input and follow the same four depth steps as in Natron.

---

## <i class="fa-solid fa-gauge-high"></i> Speed

Quality sets how exactly the blur is integrated:

| Quality | Use it for |
| --- | --- |
| **Unified** (default) | Everything: editing, playback and final renders. Exact where the eye sees it, half resolution elsewhere. |
| **Accurate** | Reference renders and checking a difficult shot. Exact everywhere, several times slower. |

> [!WARNING]
> DaVinci Resolve renders Accurate noticeably slower than other hosts.

Large **Size** values and large frames cost more.

---

## <i class="fa-solid fa-triangle-exclamation"></i> Troubleshooting

- **The plugin does not show up.** Restart the host after copying the bundle, and check the folder in the table above.
- **The first frame takes longer.** OpenDefocus compiles its shaders for your graphics card on the first render and on the first use of an effect. Hosts that can show a message on the node say so. The driver normally keeps the result, so later sessions start quickly.
- **"Rendering Failed" (Natron) or a black frame.** The reason is in the host's log.
- **The whole image is equally blurred in Depth mode.** Nothing is connected to **Depth**, so OpenDefocus uses **Size** for the whole image, as in 2D mode. Connect the depth map.
- **"Bokeh clip is not connected".** Filter Type is set to Image with nothing connected to **Bokeh**. Connect an image, or pick another filter type.
- **"no layer is connected".** OpenDefocusLayered has no image on any of its **Layer** inputs.
- **"LensDirt clip is not connected".** Lens Dirt is enabled with nothing connected to **LensDirt**. Connect an image, or turn it off.
- **"WaterMap clip is not connected".** Water Drops has a **Map** chosen with nothing connected to **WaterMap**. Connect an image, or set Map to None.
- **Bokeh image looks stretched or small.** The image is used at the size the host delivers. Resolve 21.0.0 delivers it at its own size (checked with a 512×512 image on a 1920×822 Source). If another host scales the image to the Source format, the shape is stretched, and padding it back to the Source format makes it small, because the longer side spans the blur.
- **Natron layers.** Only RGBA is processed. Layer selectors are ignored.
- **Camera input.** The optional Camera input only exists in hosts that provide the Nuke camera extension. In Natron and Resolve use the parameters on the **Camera** tab.
- **Big frames.** 4K frames can use around 2 GB of memory with Astigmatism on.
