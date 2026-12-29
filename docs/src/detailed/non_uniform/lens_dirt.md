# <i class="fa-solid fa-hand-sparkles"></i> Lens dirt
Lens dirt is dust, hairs and scratches on the front of the lens. You never see them sharp, but every light that is out of focus shows them as dark marks inside its bokeh.

The marks come from an image of your own: a photo or a painting of dirty glass. White is clean glass, black blocks the light, and a colour tints it.

---

## Example of effect
The same shot with clean glass (left) and with dust and hairs on it (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../../assets/lens_dirt_off.jpg" alt="Clean glass">
  <img src="../../assets/lens_dirt_on.jpg" alt="Dirt on the glass">
</div>

As the camera pans, the marks slide through each disc (**Shift** at 1):

<video src="../../assets/lens_dirt.mp4" controls="controls" width="100%" loop muted playsinline></video>

This is the image of the dirt that made them:

![The image of the dirt](../../assets/lens_dirt_image.jpg)

---

## Why does it occur?
The front of the lens is far too close to be in focus, so dirt on it never shows as a sharp speck in the picture. It does block a part of the light. For a point in focus that only makes it a little darker, as the light from the whole lens lands on the same spot. Out of focus the disc is a map of the glass, and the speck shows where it sits.

Light from another direction uses another part of the glass, so every disc shows other marks:

![Two lamps shine past different specks on the glass](../../assets/lens_dirt_cause.svg)
> The thick lines mark the part of the glass that each lamp uses. When a lamp moves, that part moves along, and the marks slide through its disc.

In front of the focus the light has not crossed yet, so there the marks stand upside down compared to those behind it.

---

## How to use it
1. Connect an image of the dirt to the **LensDirt** input. In the viewer, load it under **Non-uniform > Lens dirt**; on the command line use `--lens-dirt`, and in Python the `lens_dirt` argument.
2. Turn on **Enable** in the Lens Dirt group.

> [!TIP]
> Photograph a dusty piece of glass or a filter against a white, evenly lit wall, and raise the contrast until the clean parts are white. You can also paint it: soft black dots and a few thin, curled lines on white go a long way.

The image does not need the size or the shape of your footage. Use its values as they are, without a colour conversion.

---

## What do the parameters do?
### Amount
How strong the dirt is, from 0 (clean glass) to 1 (as in the image).

![Amount at 0.3, 0.6 and 1](../../assets/lens_dirt_amount.jpg)
> Amount at 0.3, 0.6 and 1

### Size
The part of the image that one disc shows, as a share of its shorter side. Smaller shows fewer and larger marks.

![Size at 0.2, 0.5 and 1](../../assets/lens_dirt_size.jpg)
> Size at 0.2, 0.5 and 1

### Shift
How far the marks move from the centre of the image to a corner. At 0 every disc shows the same marks, as with dirt on the aperture deep inside the lens. Higher values fit a lens whose front glass sits far in front, such as a wide or an anamorphic one. Outside its borders the image is mirrored, so it never runs out.

![Shift at 0, 0.5 and 1.5](../../assets/lens_dirt_shift.jpg)
> Shift at 0, 0.5 and 1.5

---

## Good to know
* Dirt takes light away: the picture gets a little darker where it is out of focus, as with real dirt. A white image changes nothing.
* Small, bright lights show the marks sharpest. A lamp with a size of its own blurs them, and an evenly lit area hides them.
* Areas in focus are not affected, and the effect fades in until a blur of about eight pixels.
* A proxy shows the same marks as the full-size render.
* [Lens presets](../lens_presets.md) leave the dirt as it is, as it belongs to your image and not to the lens.
* For uneven glass instead of dirt, see [Shimmer](./shimmer.md). For water, see [Water drops](../water_drops.md).
