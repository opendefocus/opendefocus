# <i class="fa-solid fa-meteor"></i> Coma
Coma makes the bokeh lopsided towards the corners of the image: one side of a disc gets brighter and a little narrower, the other side dimmer and wider. In the middle of the image the discs stay even.

---

## Example of effect
Small lights without coma (left) and with it (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../../assets/coma_off.jpg" alt="Coma off">
  <img src="../../assets/coma_on.jpg" alt="Coma on">
</div>

---

## Why does it occur?
Light from the corner of the image enters the lens at an angle. The edge of the lens then magnifies a little more, or less, than its middle. So every ring of the lens draws its own circle, and each circle lies a bit further to the side than the one before. Together they form a comet, with a bright tip and a dim tail. OpenDefocus draws the mild form of this, where a disc stays close to round. The name comes from the same Greek word for hair as the tail of a comet.

Fast lenses show it most when they are wide open. It is well known from photos of the night sky, where stars in the corners look like small birds.

---

## What does the parameter do?
### Amount
How strong the effect is in the corners, from -1 to 1. In between it grows evenly with the distance from the lens centre.

* A **positive** amount points the tails away from the centre.
* A **negative** amount points them towards the centre.

The top left corner with an amount of -1, 0.5 and 1:

![Amount at -1, 0.5 and 1](../../assets/coma_amount.jpg)

---

## Good to know
* The tails point the same way in front of and behind the focus. **Inverse Foreground** does not change that.
* A disc keeps its light and its place. Only the spread of the light changes.
* Discs with a radius below 4 pixels stay round, and from 16 pixels they show the full effect. Real coma also softens detail that is in focus. OpenDefocus leaves that out, so that sharp parts stay sharp.
* It combines with the other lens effects and with your own bokeh image.
* It makes a render slower, most of all together with axial aberration in Accurate.

Python: `settings.non_uniform.coma`. Command line: the same name in the `--settings` JSON, for example `{"non_uniform": {"coma": {"enable": true, "amount": 0.5}}}`.
