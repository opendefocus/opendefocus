# <i class="fa-solid fa-cloud-showers-heavy"></i> Wet lens
Wet lens puts water on the front glass of the lens itself, so close that you never see a drop. You see what the water does to light: strong lights throw large, see-through veils with thin, bright edges over the picture.

---

## Example of effect
The same shot with a dry lens (left) and a wet one (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/wet_lens_off.jpg" alt="Wet lens off">
  <img src="../assets/wet_lens_on.jpg" alt="Wet lens on">
</div>

---

## Why does it occur?
Drops and smears on the front of a lens are far out of focus. A drop bends the light of a lamp, and spreads it over a large part of the picture. Where the bent light folds over itself, it piles up into a bright line. These lines are called caustics. You also see them on the bottom of a swimming pool. That is why a veil is evenly filled, and has a thin, crisp edge of hollow curves that meet in small points.

* **Only strong lights show it.** The light of one lamp is spread over thousands of pixels, so a dim lamp gets a veil too faint to see.
* **Not every light has one.** Most of the glass is clear. A lamp behind a clear part stays clean.
* **The shape does not wobble.** Drops mostly stay where they are, so a veil keeps its shape. It changes when the light or the camera moves.
* **The lens decides how it moves.** Every lamp shines through another part of the glass. A veil always travels along with its light, but it only shows where its drop is. On a long lens that is the whole frame, so the veil keeps its shape. On a wide lens it is a small part, so a veil lights up while the light passes, changes on the way, and goes out again.

A light that crosses the frame, on a long lens (top, **Variation** 0.5) and on a wide one (bottom, **Variation** 4):

<video src="../assets/wet_lens_motion.mp4" controls="controls" width="100%" loop muted playsinline></video>

Use [Water drops](./water_drops.md) for drops that you can see, such as rain on a window.

---

## What do the parameters do?
### Threshold
Only light brighter than this makes flares and planes. Raise it when dim lights or a bright sky add too much haze.

### Amount
How much water that flares lies on the glass. With little water most lights stay clean. At 1 every light flares. Here 0.15, 0.35 and 1:

![Amount at 0.15, 0.35 and 1](../assets/wet_lens_amount.jpg)

### Flares
How much of the light the water bends into flares. 1 is what a real lens does. Go higher when the lights in your footage are clipped. Here 0.5, 1.5 and 4:

![Flares at 0.5, 1.5 and 4](../assets/wet_lens_flares.jpg)

### Flare size
How far the flares reach from their light, as a share of the frame height. Here 0.15, 0.4 and 0.8:

![Flare size at 0.15, 0.4 and 0.8](../assets/wet_lens_flare_size.jpg)

### Variation
How much of the glass comes into view over the frame. At 0 all lights flare alike, and a flare keeps its shape when its light moves. From 2 every light flares in its own way, and its flare changes as it passes other drops. Here 0, 1 and 4:

![Variation at 0, 1 and 4](../assets/wet_lens_variation.jpg)

### Detail
How fine the water is. Large, smooth drops give broad veils. Fine water gives a cloud of folds and rays around the lamp. Here 0, 0.3 and 1:

![Detail at 0, 0.3 and 1](../assets/wet_lens_detail.jpg)

### Planes
Large, round-ish shapes near one side of the frame: smears so close that only their outline is left. They never move, and light up when a light comes near. This is how much light they catch. **Plane count** and **Plane size** set how many there are and their radius, as a share of the frame height. Here 0, 0.5 and 2:

![Planes at 0, 0.5 and 2](../assets/wet_lens_planes.jpg)

### Streaks
Contrast of the fine streaks in the planes, as in wiped glass. From 0.25 they look like wrinkled film. Here 0, 0.15 and 0.5:

![Streaks at 0, 0.15 and 0.5](../assets/wet_lens_streaks.jpg)

### Soft drops
Milky smudges for daylight, when no light is strong enough to flare. They are bright on the outer side and dark on the side of the middle of the frame. **Drop size** is their radius, as a share of the frame height. Here 0, 0.15 and 0.4:

![Soft drops at 0, 0.15 and 0.4](../assets/wet_lens_soft_drops.jpg)

### Speed
How fast the water creeps down the glass. 1 looks real: you hardly notice it within a shot. At 0 the water stands still.

### Seed
Every seed gives other water. Try a few: it decides which lights flare, and where the planes are.

![Three seeds](../assets/wet_lens_seed.jpg)

---

## Recipes

| Look | Amount | Flares | Flare size | Detail | Planes | Soft drops |
| --- | --- | --- | --- | --- | --- | --- |
| Rainy night, one lamp flares | 0.3 | 0.5 | 0.45 | 0.05 | 0.2 | 0 |
| Headlight with a huge veil | 0.6 | 1 or more | 0.6 | 0 | 0 | 0 |
| Cloud of light around a lamp | 1 | 0.5 | 0.25 | 1 | 0 | 0 |
| Smears that light up as lamps pass | 0 | 0 | | | 1 | 0 |
| Spray in daylight | 0 | 0 | | | 0 | 0.3 |

---

## Good to know
* The water follows the frame number: frame 100 always looks the same, whichever frames you render before it. In the plugin this is the time of the host. On the command line and in Python, set `frame` for every frame.
* The effect works on the finished, blurred picture, after water drops and before lateral chromatic aberration, diffusion and bloom. Alpha does not change.
* Only lights inside the frame flare.
* The light in a flare is added to the picture. The lamp itself does not get darker.
* The effect needs the whole frame, also when a host asks for a small part of it.
* A 1080p frame takes about 20 ms longer in Fast and 40 ms longer in Accurate on an Apple M1 Max. All water at once takes 45 and 100 ms.

Python: `settings.post.wet_lens`. Command line: the same name in the `--settings` JSON, for example `{"post": {"wet_lens": {"enable": true, "flares": 1.0}}}`.
