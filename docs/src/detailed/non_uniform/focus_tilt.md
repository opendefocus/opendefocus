# <i class="fa-solid fa-angles-up"></i> Focus tilt
Focus tilt lets the plane of focus lean. One side of the frame then focuses closer to the camera than the other, as with a tilt lens. It can keep a whole floor sharp, or leave only a narrow strip of the image sharp.

---

## Example of effect
A tiled square, focused halfway. Without focus tilt (left) the blur grows to both sides of the focus. With it (right) the plane of focus lies on the floor: every tile is sharp, and the posts melt away towards the top.

<div class="compare" data-before="Off" data-after="On">
  <img src="../../assets/focus_tilt_off.jpg" alt="Focus tilt off">
  <img src="../../assets/focus_tilt_on.jpg" alt="Focus tilt on">
</div>

---

## Why does it occur?
Normally the lens stands parallel to the sensor, and everything at one distance is sharp together. When the lens is tilted, the plane of focus tilts with it, much further than the lens itself. Photographers use this to keep a table or a landscape sharp from front to back. The other way around it gives real streets the shallow focus of a miniature.

It also happens by accident: with a lens that is held loose in front of the camera, or an element that is not mounted straight.

---

## What does the parameter do?
### Amount
How much the blur changes from the lens centre to as far as the corners of the frame, in pixels like **Size**. In between it grows evenly.

* A **positive** amount focuses the side that **Angle** points at closer to the camera.
* A **negative** amount focuses it farther away.

To keep a floor sharp, focus on the middle of the image, leave **Angle** at -90 and raise the amount until the floor is sharp at the bottom. It is then sharp everywhere.

### Angle
The direction of the lean, in degrees: 0 is right, 90 is up and -90, the default, is down. The sharp line runs across it.

A flat wall in focus, with an angle of 0, 90 and 30:

![Angle at 0, 90 and 30](../../assets/focus_tilt_angle.jpg)

---

## Good to know
* In Depth mode the blur never passes **Max Size**. In 2D mode it can become larger than **Size**.
* **Size Multiplier** scales the amount along with the size.
* It works together with [Field curvature](./field_curvature.md).
* A band set with **Protect** leans too.
* Only the focus changes. The perspective stays as it was filmed.

Python: `settings.non_uniform.focus_tilt`. Command line: the same name in the `--settings` JSON, for example `{"non_uniform": {"focus_tilt": {"enable": true, "amount": 20, "angle": -90}}}`.
