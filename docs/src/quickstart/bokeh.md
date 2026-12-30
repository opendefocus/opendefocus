# <i class="fa-solid fa-circle"></i> Bokeh

## Bokeh tab
OpenDefocus includes an easy to use and extended bokeh tab. Allowing you to create any bokeh you'd like.

You can find the settings under the tab `Bokeh`.

---

### Filter type
The **Filter Type** parameter defines the shape creation. The plugin offers four choices:

* **Simple** (default): the fast built-in filter. It ignores the other Bokeh settings, which are greyed out.
* **Disc**: a round bokeh shape.
* **Blade**: a polygon shape similar to the `f`-stop blades.
* **Image**: the image connected to the **Bokeh** input is the bokeh shape. Crop it to the bounds of the bokeh, and keep its proportions: a non-square image gives a non-square shape. The generated-shape parameters are greyed out.

---

#### Blade
When Blade is selected, the number of blades is set by the **Blades** parameter (3 to 16 on the slider, default 5). Blades is greyed out for Disc, Simple and Image. The sharpness is defined by the **Curvature** parameter (default 0.5). Setting a value to 1 will make it entirely circular. Setting the value to 0 will make the corners sharp.

![Sharp](../assets/sharp.jpg)
![Circular](../assets/circular.jpg)
> Curvature comparison, curvature 0 and curvature 1

---

Under Disc and Blade, the other Bokeh parameters (Radius, Ring Color, Inner Color, Ring Size, Outer Blur, Inner Blur, Angle, Aspect Ratio, the Noise parameters and the [onion rings](../detailed/bokeh.md#onion-rings)) shape the result.
