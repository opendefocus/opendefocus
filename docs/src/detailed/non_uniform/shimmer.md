# <i class="fa-solid fa-star"></i> Shimmer
Glass is never perfectly even. Its tiny bumps, brush marks and scratches bend the light a little, so a real bokeh disc shows silky streaks, soft bright patches and a fine grain. Shimmer adds that look. Each disc shows its own part of the pattern, and the pattern drifts through the disc while a light or the camera moves, so moving highlights glitter instead of dragging the same picture along.

> [!TIP]
> Shimmer is most visible on lone, bright highlights with a large bokeh. An evenly lit area stays even, and the total light of the image does not change.

---

## What do the parameters do?
* **Amount** sets how strong the pattern is, from 0 (none) to 1.
* **Scale** sets the size of the pattern as a share of the frame width. Smaller values give finer and more streaks, larger values broader ones. A proxy shows the same pattern as the full-size render.
* **Angle** sets the direction of the streaks in degrees.
* **Seed** picks another part of the pattern. The same seed always gives the same image, so a frame looks the same every time it renders.

---

## Limits
* Discs smaller than about two pixels are not affected, and the effect fades in until about eight pixels, as such small discs cannot show a pattern.
* Detail finer than a pixel is averaged instead of flickering, so a very small scale shows little or nothing.
* The pattern has no colour of its own; it brightens and dims the light of the disc.
* Accurate quality is slower with shimmer on.
