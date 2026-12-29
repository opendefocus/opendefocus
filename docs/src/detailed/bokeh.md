# <i class="fa-solid fa-circle"></i> Bokeh

OpenDefocus has a bokeh creation tool built in, on the Bokeh tab. This allows you to easily create realistic looking bokeh shapes.

---
## Filter type
The **Filter Type** parameter selects one of four shapes:

1. Simple
2. Disc
3. Blade
4. Image

### Simple
The fast built-in filter. It is calculated on the fly, which costs a little less work. The other Bokeh parameters are ignored and greyed out.

### Disc
This shape does not have any edges and is perfectly circular.

![Disc](../assets/circular.jpg)

### Blade
This shape allows you to set the number of corners with **Blades** (3 to 16 on the slider, default 5), and adjust its curvature with **Curvature** (default 0.5).

![Blade](../assets/blade.jpg)

### Image
The image connected to the **Bokeh** input is used as the shape. It can be RGBA or alpha, the whole image is used and its proportions are kept, so crop it to the bounds of the bokeh. The generated-shape parameters are greyed out. Without a connected image the render fails and the log says "Bokeh clip is not connected".

To see the shape while you adjust it, set **View** on the Defocus tab to [Bokeh](views.md#bokeh).

---
## Shape parameters
With Disc or Blade selected, these parameters shape the bokeh:

* **Radius**: the radius of the bokeh kernel.
* **Ring Color** and **Ring Size**: the brightness and width of the bokeh ring.
* **Inner Color**: the brightness of the bokeh interior.
* **Outer Blur** and **Inner Blur**: the softness of the outer and inner bokeh edges.
* **Angle**: the rotation of the bokeh shape.
* **Aspect Ratio**: the squeeze of the bokeh shape.
* **Noise Size**, **Noise Intensity**, **Noise Octaves** and **Noise Seed**: the noise applied to the bokeh shape.
* **Onion Rings Count** and **Onion Rings Intensity**: the fine rings inside the bokeh, see [Onion rings](#onion-rings).

Blades is only enabled for Blade.

---
## Onion rings
Onion rings are fine, concentric rings inside a bokeh disc, like a cut onion. Many modern lenses show them in bright, out of focus lights.

The same lights without onion rings (left) and with them (right):

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/onion_rings_off.jpg" alt="Onion rings off">
  <img src="../assets/onion_rings_on.jpg" alt="Onion rings on">
</div>

### Why do they occur?
Modern lenses use aspherical elements, which are not a part of a ball like a normal lens. They are too hard to polish the usual way, so most are pressed in a mould. That mould is cut on a lathe, which turns it round while a diamond tip moves from the rim to the centre. The tip leaves very fine, circular grooves, and every lens pressed in the mould gets a copy of them.

![A lathe leaves grooves in the mould, the lens copies them and the bokeh shows them](../assets/onion_rings_cause.svg)

In focus you do not see the grooves, as all light still lands on one point. Out of focus a disc is a map of the glass, and each groove shows as a slightly brighter or darker ring. That is also why the rings look the same in every disc, and why they get cut off with the disc when it is a polygon or a cat eye.

### What do the parameters do?
**Onion Rings Count** is the number of rings from the centre to the rim. They get closer together towards the rim.

![Count at 5, 10 and 20](../assets/onion_rings_count.jpg)

**Onion Rings Intensity** is how strong the rings are, from 0 (off, the default) to 1, where the dark rings are black. Real lenses are mostly below 0.3.

![Intensity at 0.15, 0.35 and 0.8](../assets/onion_rings_intensity.jpg)

The rings follow the shape of the bokeh: its blades, **Angle** and **Aspect Ratio**.

![Onion rings in a Disc, a Blade and a squeezed Disc](../assets/onion_rings_shape.jpg)

### Good to know
* They need the Disc or Blade filter type. With Image, paint the rings in your image instead.
* They only move light around inside a disc. The total light of the image does not change.
* Small discs cannot show fine rings, so there the rings fade out instead of flickering.
* A high **Ring Size** or **Inner Blur** covers the outermost rings.
* Accurate renders up to a third slower with onion rings on, Unified a few percent.
