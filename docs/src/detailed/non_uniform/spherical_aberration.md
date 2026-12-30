# <i class="fa-solid fa-bullseye"></i> Spherical aberration
Spherical aberration is an artifact of lenses whose edge focuses light at a different distance than their centre. It changes how brightness is spread over a bokeh disc, and which way it changes depends on which side of the focal plane the disc is on.

* Behind the focal plane (far field) the disc gets a bright rim and a dim centre.
* In front of the focal plane (near field) the disc gets a bright core and a soft, dim edge.

> [!TIP]
> The total light of a disc does not change, it is only redistributed. Discs smaller than about two pixels are not affected, and the effect fades in until about eight pixels, as such small discs cannot show a profile.

---

## Example of effect
The same lights behind the focus without spherical aberration (left) and with an **Amount** of 0.7 (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../../assets/spherical_aberration_off.jpg" alt="Spherical aberration off">
  <img src="../../assets/spherical_aberration_on.jpg" alt="Spherical aberration on">
</div>

---

## What does the Amount parameter do?
It sets how strongly the light is pushed towards the rim (far field) or the core (near field). Positive values do what is described above, negative values swap the two sides of the focal plane. The range is -1 to 1.

---

## Limits
* With a custom bokeh image the profile is applied on top of the image, and the disc keeps its energy only approximately, as the image has its own brightness distribution.
* It combines with the other non-uniform effects, but it is a little slower than a plain disc: the more discs are in the image, the more work the profile adds.
