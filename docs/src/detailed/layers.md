# <i class="fa-solid fa-layer-group"></i> Merging render layers
Do you have a shot in several render layers, such as a character, the set and a foreground? Use **OpenDefocus Layered** to defocus and merge them in one node. Every layer keeps its own depth, soft edges show what is really behind them, and a blurred foreground cuts its shape into the lights further back.

It is a second plugin in the same install, for up to eight layers. It also works for a subject with a clean plate, or for the slices of a deep image.

---

## Example of effect
A night scene with one branch close to the camera as a second layer. The lamps behind the branch show the shape of its leaves.

![A wizard in focus, lamps far away, and a blurred branch in front of some of them](../assets/layers_night.jpg)

---

## Why use layers?
**The background is really there.** With one image, OpenDefocus has to guess what lies behind the soft edge of a blurred foreground. With layers it looks at the layer behind.

**Blurred objects cut into the bokeh behind them.** You can also defocus every layer in a node of its own and merge the results. Then a blurred leaf only dims the light behind it (left). In a real lens, some of the rays of that light hit the leaf and others pass it, so you see the shape of the leaf inside the bokeh (right):

![The same lamps after a merge, and as layers](../assets/layers_compared.jpg)

**One set of controls.** All layers share the same focus, size and lens effects, so they cannot drift apart.

---

## How do you use it?
1. Add **OpenDefocus Layered** from the **OpenDefocus** group of your host.
2. Connect your images to **Layer1**, **Layer2** and so on. **Layer1 lies at the back**, and every next layer lies in front of the ones before it. You may leave inputs open.
3. Give every layer a depth: connect its depth map to the **Depth** input with the same number, or leave that open and set **Layer 1 Depth**, **Layer 2 Depth** and so on in the **Layers** group. One number is enough for a flat card or a small object.
4. Set **Math**, **Focal Plane** and **Size** as in [OpenDefocus](../quickstart/options.md). They count for all layers.

> [!IMPORTANT]
> The order of the inputs decides what lies in front. Depth only decides how blurred a layer is. When you swap two objects in depth, swap their inputs too.

Every layer needs its own alpha: an opaque image hides everything behind it. The layers may have different sizes. Outside its image a layer is empty.

There is no **Defocus Mode**: this plugin always works with depth.

### Splitting a deep image
OpenDefocus does not read deep images. Cut the deep image into a few ranges of depth with the deep nodes of your compositing software, flatten each range to a normal image with its depth, and connect the furthest range to **Layer1**. Put the cuts between objects, not through them: a surface that runs through a cut shows a faint seam when it is blurred.

---

## Good to know
* **More layers take more time and memory.** At 1080p with a blur of 40 pixels, on an Apple M1 Max:

  | Layers | Unified | Accurate | Memory (Unified) |
  | --- | --- | --- | --- |
  | 1 | 0.07 s | 0.14 s | 0.6 GB |
  | 2 | 0.18 s | 0.9 s | 0.9 GB |
  | 4 | 0.45 s | 3.3 s | 1.4 GB |
  | 8 | 1.1 s | 12 s | 2.6 GB |

  The empty part of a layer costs little, so a small object is cheaper than a full frame.
* **Eclipsed Bokeh** only acts within the frontmost layer. The lights of the other layers are cut by the layers in front of them anyway.
* **The host needs to give an effect several inputs.** Natron does. The Edit and Color pages of DaVinci Resolve give an effect only its clip, so the plugin does not show up there.

On the command line, [`opendefocus-cli`](https://github.com/opendefocus/opendefocus/blob/main/crates/opendefocus-cli/README.md) does the same with `--layer` and `--layer-depth`.
