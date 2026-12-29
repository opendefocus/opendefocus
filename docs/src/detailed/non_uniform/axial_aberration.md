# <i class="fa-solid fa-down-left-and-up-right-to-center"></i> Axial aberration
Axial aberration, or also called *longitudinal aberration* is an artifact that occurs depending on the focus distance. It inverts the chromatic aberration depending on if it is in the near, or far field. Most often this is a combination of purple and green.

## Example image of effect
A string of lanterns hangs from close to the camera, past the wizard, to far behind the pier. In front of the focus the lanterns get red rims, at the focus they are sharp, and behind it the rims are green and blue:

![Lanterns behind and in front of the focus](../../assets/lanterns_axial_aberration.jpg)

A photo with each of the three pairs of colours. Notice the aberration that changes depending on the near and far field.

![Axial aberration green purple](../../assets/axial_aberration_greenpurple.jpg)
![Axial aberration blue yellow](../../assets/axial_aberration_blueyellow.jpg)
![Axial aberration red blue](../../assets/axial_aberration_redblue.jpg)
> Green / Purple, Blue / Yellow and Red / Blue.

---

## Why does it occur?
Below is a video that shows the light ray entering the lens. But each light frequency is hitting the focal point at a different angle. This causes the chromatic aberration to change depending on the focus point. Also notice how the light rays inverse in the near field and the far field.

> [!TIP]
> Near field is after the individual lines have collided (closer to the sensor), far field is before they have collided (closer to the lens).

<video src="../../assets/light_rays_explained.webm" controls="controls" width="100%" loop></video>

---

## What does the Amount parameter do?
It sets the angle light rays enters the lens:

<video src="../../assets/axial_aberration_offset.webm" controls="controls" width="100%" loop></video>

---

## What does the Colors parameter do?
It chooses the pair of colours: **Red / Blue**, **Blue / Yellow** or **Green / Purple**. A negative **Amount** swaps the two sides of focus.

**Custom** takes the two colours from **Front Color**, for the fringes in front of the focus, and **Back Color**, for those behind it. Use it to match a real lens: pick both colours from a frame of it. Only the hue and how strong the colour is count, not how bright it is: a dark red gives the same fringe as a bright one, and white or grey gives none.

A green behind the focus and a pink in front of it, as many fast lenses have:

![Custom colours](../../assets/axial_aberration_custom.jpg)
