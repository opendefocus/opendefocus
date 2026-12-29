# <i class="fa-solid fa-circle-dot"></i> Field curvature
Field curvature makes the corners of the image focus at another distance than the centre. With the centre sharp, a flat wall melts away towards the corners. It gives many old lenses their sharp middle and soft, swirling edges.

---

## Example of effect
A flat brick wall in focus, without field curvature (left) and with it (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../../assets/field_curvature_off.jpg" alt="Field curvature off">
  <img src="../../assets/field_curvature_on.jpg" alt="Field curvature on">
</div>

---

## Why does it occur?
A simple lens does not focus on a flat plane, but on a curved surface like the inside of a bowl. The sensor is flat, so when the bowl touches it in the middle, the image lands in front of the sensor at the corners. Lens designers add elements that flatten the bowl. Older and simpler lenses keep part of it.

Seen from the camera, the plane of focus is a bowl too. That is why field curvature does more than soften the corners: something closer or farther away than your subject can be sharp there.

---

## What does the parameter do?
### Amount
How much the blur changes at the corners of the frame, in pixels like **Size**. In between it grows with the square of the distance from the lens centre: halfway to the corner it is a quarter of the amount.

* A **positive** amount focuses the corners closer to the camera.
* A **negative** amount focuses them farther away.

The left part of a wall with a **Size** of 10 in 2D mode, with an amount of -25, 0 and 10:

![Amount at -25, 0 and 10](../../assets/field_curvature_amount.jpg)

In 2D mode the image is treated as closer than the focus. A positive amount therefore makes the blur smaller towards the corners until it is sharp, and larger again beyond that, and a negative amount makes it larger.

---

## Good to know
* In Depth mode the blur never passes **Max Size**, also not in the corners. In 2D mode it can become larger than **Size**.
* **Size Multiplier** scales the amount along with the size.
* The bend starts at the lens centre, like the other lens effects.
* A band set with **Protect** is bent too: it stays sharp in the centre only.

Python: `settings.non_uniform.field_curvature`. Command line: the same name in the `--settings` JSON, for example `{"non_uniform": {"field_curvature": {"enable": true, "amount": 20}}}`.
