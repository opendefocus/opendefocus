# <i class="fa-solid fa-star"></i> Shimmer
Glass is never perfectly even. Its tiny bumps bend the light a little, and blue a little more than red, so a real bokeh disc shows soft bright bands with an orange and a blue side. Shimmer adds that look. Each disc shows its own part of the pattern: some are full of bands, others nearly clean. The pattern drifts through the disc while a light or the camera moves, so moving highlights glitter softly instead of dragging the same picture along.

> [!TIP]
> Shimmer is most visible on lone, bright highlights with a large bokeh. An evenly lit area stays even, and the total light of the image does not change.

---

## What do the parameters do?
* **Amount** sets how strong the pattern is, from 0 (none) to 1.
* **Color** sets how strongly the bands are tinted, from 0 (none) to 1.
* **Scale** sets the size of the pattern as a share of the frame width. Smaller values give finer and more bands, larger values broader ones. A proxy shows the same pattern as the full-size render.
* **Angle** sets the direction of the bands in degrees.
* **Seed** picks another part of the pattern. The same seed always gives the same image, so a frame looks the same every time it renders.

---

## Limits
* Discs smaller than about two pixels are not affected, and the effect fades in until about eight pixels, as such small discs cannot show a pattern.
* Detail finer than a pixel is averaged instead of flickering, so a very small scale shows little or nothing.
* A disc that is small compared to the pattern stays nearly clean. Lower the scale to see bands in small discs.
* Accurate quality is slower with shimmer on.
