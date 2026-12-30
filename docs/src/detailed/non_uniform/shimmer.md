# <i class="fa-solid fa-star"></i> Shimmer
Shimmer is the texture inside a bokeh disc: soft bright bands, or thin lines, with the colours of a rainbow at their sides. A perfect lens draws every out of focus light as an even disc. A real one never does.

What sets it apart from a texture on the bokeh shape is that every disc looks different. Some are full of bands, others are nearly clean, and the bands drift through a disc while its light or the camera moves. That is why moving highlights seem to glitter.

---

## Example of effect
The same lights without shimmer (left) and with it (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../../assets/shimmer_off.jpg" alt="Shimmer off">
  <img src="../../assets/shimmer_on.jpg" alt="Shimmer on">
</div>

In motion the bands move slower than the lights, so each disc keeps changing:

<video src="../../assets/shimmer.mp4" controls="controls" width="100%" loop muted playsinline></video>

---

## Why does it occur?
No piece of glass is perfectly even. Polishing and moulding leave tiny bumps on its surface, and the glass itself is not the same everywhere. The same goes for a filter or a window in front of the lens.

* **Bands.** A bump works like a very weak lens and bends the light that passes it a little. Where the bent light comes together there is a bright band, where it spreads out it is darker. It is the same effect as the bright lines on the bottom of a swimming pool. In focus all that light still lands on nearly the same point and you do not notice it. Out of focus the disc is a map of the glass, and the bumps become visible.
* **Colour.** Glass bends every colour by a slightly different angle, blue more than red, just as a prism does. The colours of a band land next to each other. When they are close together you only see an orange and a blue side, and when they are further apart the whole rainbow.
* **A different pattern in every disc.** Light from two lamps enters the lens at two different angles, and crosses a different part of the glass on its way:

![Two lamps shine through different parts of the uneven glass](../../assets/shimmer_cause.svg)
> The thick lines mark the part of the glass that each lamp uses. When a lamp moves, that part moves along, and the bands drift through its disc.

> [!TIP]
> Shimmer is not the only texture in real bokeh. *Onion rings* are the circles that the mould of an aspherical lens leaves, and dust shows as small dark spots. [Lens dirt](./lens_dirt.md) adds the dust, and the [bokeh settings](../bokeh.md) the rings.

---

## What do the parameters do?
### Amount
How strong the pattern is, from 0 (none) to 1.

![Amount at 0.3, 0.6 and 1](../../assets/shimmer_amount.jpg)

### Color
How strongly the bands are coloured, from 0 (none) to 1. The brightness of the bands stays the same.

![Color at 0, 0.6 and 1](../../assets/shimmer_color.jpg)

### Rainbow
How far the glass parts the colours. At 0 they are close together, and a band has an orange and a blue side. At 1 it is a full rainbow, from red over yellow and green to violet. The default of 0.5 is in between.

![Rainbow at 0, 0.5 and 1](../../assets/shimmer_rainbow.jpg)

> With Color at 1. The light of a lamp has to hold a colour to show it: a white light shows the whole rainbow, and an orange lamp hardly any blue.

### Softness
The look of the glass, from thin, sharp lines as of worn or scratched glass (0) to broad, soft bands (1). The default of 0.9 shows bands with a hint of the lines.

![Softness at 0, 0.5 and 1](../../assets/shimmer_softness.jpg)

### Scale
The size of the pattern as a share of the frame width. Smaller values give finer and more bands, larger values broader ones. A proxy shows the same pattern as the full-size render.

![Scale at 0.15, 0.35 and 0.7](../../assets/shimmer_scale.jpg)

### Angle
The direction of the bands in degrees.

![Angle at 0, 25 and 90](../../assets/shimmer_angle.jpg)

### Seed
Picks another part of the pattern. The same seed always gives the same image, so a frame looks the same every time it renders.

![Seeds 0, 1 and 2](../../assets/shimmer_seed.jpg)

---

## How to match a real lens
1. Find a shot from that lens with lone, bright lights far out of focus.
2. Set **Softness** to the kind of texture you see, bands or lines.
3. Set **Scale** until a disc holds about as many bands as in the shot, and turn them with **Angle**.
4. Raise **Amount** and **Color** until it matches, and set **Rainbow** by the number of colours you can tell apart. Real shimmer is often weaker than you remember.

---

## Good to know
* Shimmer is most visible on lone, bright highlights with a large bokeh. An evenly lit area stays even, and the total light of the image does not change.
* A disc that is small compared to the pattern stays nearly clean. Lower the scale to see bands in small discs.
* Discs smaller than about two pixels are not affected, and the effect fades in until about eight pixels, as such small discs cannot show a pattern.
* Detail finer than a pixel is averaged instead of flickering, so a very small scale shows little or nothing.
* Rendering takes longer with shimmer on, and Accurate takes longest at a low softness.
