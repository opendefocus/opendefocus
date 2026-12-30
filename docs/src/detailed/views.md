# <i class="fa-solid fa-eye"></i> Views
A blurred shot is a poor place to judge a lens in. The **View** parameter (Defocus tab) shows the lens itself, or the focus, in place of the result.

* **Result** (default): the defocused image.
* **Bokeh**: the bokeh shape alone.
* **Bokeh Grid**: points of light all over the frame, which show what the lens effects do.
* **Focus**: which parts of the image are in focus.

With an [Input Encoding](../quickstart/inputs.md#input-encoding) other than Linear, a view comes out in that encoding like the result does, so the viewer of your host shows it correctly.

!!! warning annotate "Before the final render"
    A view replaces the image in every render, also in the final one. Set **View** back to **Result** when you are done.

---

## Bokeh
The shape from the Bokeh tab, as large as fits the frame. It shows the ring, the blades and the noise, without any lens effect. With **Filter Type** on **Image** it shows the connected image, and with **Simple** an even disc.

![A bokeh with seven blades](../assets/view_bokeh.jpg)

---

## Bokeh Grid
Every light is drawn as the bokeh that it would become at that place in your shot. Here with catseye, axial aberration and spherical aberration:

![The bokeh grid](../assets/view_bokeh_grid.jpg)

* The discs have the blur size of your shot: **Size** in 2D mode and **Max Size** (or **Camera Max Size**) in Depth mode with a depth map. They stay smaller where they would touch.
* **Grid Side** shows the discs behind the focus or in front of it. Many effects turn around there.
* The size changes across the grid with [Field curvature](./non_uniform/field_curvature.md) and [Focus tilt](./non_uniform/focus_tilt.md), and the shape follows the f-stop with [Iris](./camera_input.md#iris).
* Highlight Boost, the effects on the Post tab and [Eclipsed bokeh](./non_uniform/eclipsed_bokeh.md) are not part of the grid.

Keep **Quality** on **Unified** while you adjust the lens. The grid then shows in a fraction of a second.

Both bokeh views use the size of the Source, but not its pixels, and they need no Depth.

---

## Focus
Colours over your shot show what is in focus: green is sharp, red lies in front of the focus and blue behind it. Use it to set **Focal Plane** and **Protect**. It needs Depth mode.

With **Protect** at 0 only a thin line is exactly in focus, so look for the border between red and blue. This picture has a **Protect** of 1.5:

![The focus view](../assets/view_focus.jpg)

---

Python: `settings.render.result_mode` and `settings.render.bokeh_grid_in_front`. In the viewer, the choice is on the Defocus tab.
