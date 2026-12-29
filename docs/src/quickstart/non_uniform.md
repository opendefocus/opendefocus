# <i class="fa-solid fa-shapes"></i> Non uniform

The Non-Uniform tab is responsible for any effects that are unique depending on their depth and position on screen. This can be a cutting, cropping, scaling, etc. effect.

This is where it gets really fun. There are now more effects than ever, including effects that were technically not possible at all before.

For a detailed technical explanations about these effects, like how they occur physically, I'd refer you to the [<i class="fa-solid fa-shapes"></i> Non uniform](../detailed/non_uniform/index.md) page.

To start from a complete look, choose a [**Lens Preset**](../detailed/lens_presets.md) at the top of the tab. It also sets the Bokeh and Post tabs.

Each effect has its own group with an **Enable** checkbox. Its other parameters are greyed out until the checkbox is on.

A negative **Amount** reverses an effect: catseye cuts from the other side, astigmatism squeezes the bokeh along the other axis, the barndoors invert as with **Inverse**, axial aberration swaps its colours, spherical aberration swaps the sides of focus that get a bright rim and a bright core, and coma turns its tails around.

The **Inverse Foreground** parameter, below **Lens Preset**, is on by default. See [Inverse non uniform in foreground](#inverse-non-uniform-in-foreground).

---

## Catseye
[<i class="fa-solid fa-cat"></i> Catseye](../detailed/non_uniform/catseye.md) is an effect that cuts the bokeh by itself depending on the position. It is not visible in the center, but most visible in the edges.

Its parameters are **Amount** (-2 to 2, slider -1 to 1, default 0.5), **Gamma**, **Softness** and **Inverse**. Gamma sets how the catseye grows towards the edge: above 1 it starts closer to the centre, below 1 it stays near the edge.

![Catseye](../assets/catseye.jpg)

---

## Barndoors
[<i class="fa-solid fa-door-open"></i> Barndoors](../detailed/non_uniform/barndoors.md) is an effect that occurs when light is blocked by a barndoor/flare. This is attached to the lens itself.

With OpenDefocus all sides can be controlled uniquely: **Top**, **Bottom**, **Left** and **Right** each have their own position.

<video src="../assets/barndoors_animated.webm" controls="controls" width="100%" loop></video>

---

## Astigmatism
Bokehs can appear stretched at the corners, this is called [<i class="fa-solid fa-expand"></i> Astigmatism](../detailed/non_uniform/astigmatism.md) in lens terms (note: eye astigmatism is something different).

![Astigmatism](../assets/astigmatism.jpg)

---

## Axial aberration
[<i class="fa-solid fa-down-left-and-up-right-to-center"></i> Axial aberration](../detailed/non_uniform/axial_aberration.md) is affected by light rays not entering the lens the same way depending on the focus distance. Instead of regular chromatic aberration that shifts the edges of the image, this is on a bokeh level.

<div class="compare" data-before="Focus in front" data-after="Focus behind">
  <img src="../assets/axial_foreground.jpg" alt="Focus in front">
  <img src="../assets/axial_background.jpg" alt="Focus behind">
</div>

> Focus on foreground and background, notice the shift from red on the outside to blue on the outside of the bokeh.

It is also possible to change the colour combination with the **Colors** parameter. All the options are:

* Red / Blue (default)
* Blue / Yellow
* Green / Purple

---

## Spherical aberration
[<i class="fa-solid fa-bullseye"></i> Spherical aberration](../detailed/non_uniform/spherical_aberration.md) moves the light inside a bokeh: behind the focus to a bright rim, like a soap bubble, and in front of the focus to a bright core.

Its parameter is **Amount** (-1 to 1, default 0.5). Negative swaps both sides of the focus.

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/spherical_aberration_off.jpg" alt="Spherical aberration off">
  <img src="../assets/spherical_aberration_on.jpg" alt="Spherical aberration on">
</div>

---

## Coma
[<i class="fa-solid fa-meteor"></i> Coma](../detailed/non_uniform/coma.md) makes one side of the bokeh brighter and the other dimmer towards the corners of the image, as fast lenses do wide open.

Its parameter is **Amount** (-1 to 1, default 0.5): positive points the tails away from the centre, negative towards it.

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/coma_off.jpg" alt="Coma off">
  <img src="../assets/coma_on.jpg" alt="Coma on">
</div>

---

## Shimmer
[<i class="fa-solid fa-star"></i> Shimmer](../detailed/non_uniform/shimmer.md) draws the soft, tinted bands of uneven glass inside the bokeh, different in every disc. The page explains what causes it and shows every setting.

Its parameters are **Amount** (0 to 1, default 0.6), **Color** (tint of the bands, 0 to 1, default 0.6), **Softness** (from thin lines at 0 to broad bands at 1, default 0.9), **Scale** (size of the pattern), **Angle** (direction of the bands) and **Seed**.

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/shimmer_off.jpg" alt="Shimmer off">
  <img src="../assets/shimmer_on.jpg" alt="Shimmer on">
</div>

---

## Lens dirt
[<i class="fa-solid fa-hand-sparkles"></i> Lens dirt](../detailed/non_uniform/lens_dirt.md) shows dust, hairs and scratches on the front of the lens inside the bokeh. It takes them from an image that you connect to the **LensDirt** input: white is clean glass, black blocks the light.

Its parameters are **Amount** (0 to 1, default 1), **Size** (the part of the image in one bokeh, default 0.5) and **Shift** (how far the marks move from the centre of the frame to a corner, default 0.5).

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/lens_dirt_off.jpg" alt="Lens dirt off">
  <img src="../assets/lens_dirt_on.jpg" alt="Lens dirt on">
</div>

---

## Field curvature
[<i class="fa-solid fa-circle-dot"></i> Field curvature](../detailed/non_uniform/field_curvature.md) focuses the corners of the image at another distance than the centre, as many old lenses do.

Its parameter is **Amount**: how much the blur changes at the corners, in pixels (default 10). Positive focuses the corners closer to the camera, negative farther away.

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/field_curvature_off.jpg" alt="Field curvature off">
  <img src="../assets/field_curvature_on.jpg" alt="Field curvature on">
</div>

> A flat wall in focus: the centre stays sharp, the corners do not.

---

## Focus tilt
[<i class="fa-solid fa-angles-up"></i> Focus tilt](../detailed/non_uniform/focus_tilt.md) lets the plane of focus lean, as with a tilt lens. One side of the frame focuses closer than the other, which can keep a whole floor sharp.

Its parameters are **Amount** (how much the blur changes, in pixels, default 10) and **Angle** (the side that focuses closer, default -90 for the bottom).

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/focus_tilt_off.jpg" alt="Focus tilt off">
  <img src="../assets/focus_tilt_on.jpg" alt="Focus tilt on">
</div>

> The whole floor is in focus, the posts melt away towards the top.

---

## Inverse non uniform in foreground
The **Inverse Foreground** parameter is on by default. This is optically accurate. This is a technical story so the explanation can be found on the [<i class="fa-solid fa-circle-half-stroke"></i> Inverse foreground](../detailed/non_uniform/inverse_foreground.md) page. In simple terms, the light rays cross in the focus, so the foreground gets the bokeh and the effects turned by half a turn.

What happens visually, is the following:

<div class="compare" data-before="All out of focus" data-after="Background in focus">
  <img src="../assets/inverse_out_of_focus.jpg" alt="Everything out of focus">
  <img src="../assets/inverse_focus.jpg" alt="Focus on the background">
</div>

> In the left image, everything is out of focus. In the right image the foreground is now in the out of focus, but in the foreground, and the background is in focus. Notice how the non uniform shapes across the edges of the image are inversed.

---

## Eclipsed bokeh
Turn on **Eclipsed Bokeh** to let blurred foreground objects cut into the bokeh of the background, instead of only dimming it. More on the [<i class="fa-solid fa-moon"></i> Eclipsed bokeh](../detailed/non_uniform/eclipsed_bokeh.md) page.

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/eclipsed_bokeh_off.jpg" alt="Eclipsed bokeh off">
  <img src="../assets/eclipsed_bokeh_on.jpg" alt="Eclipsed bokeh on">
</div>

> Reeds in front of the lights of a village, without and with eclipsed bokeh.
