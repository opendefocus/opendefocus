# <i class="fa-solid fa-wand-magic-sparkles"></i> Lens presets
A lens preset sets many effects at once, so that you have a look to start from. Most are inspired by a kind of lens that is used on films.

**Lens Preset** is at the top of the Non-Uniform tab. Choose one, and the normal parameters take its values. Change any of them after that, and the choice shows **Custom**. To see what a preset does over the whole frame, set **View** to [Bokeh Grid](./views.md#bokeh-grid).

| Preset | Look |
| --- | --- |
| [Clean](#clean) | Even, round discs. |
| [Anamorphic](#anamorphic) | Narrow ovals. |
| [Golden age](#golden-age) | Cut discs and dark corners. |
| [Seventies](#seventies) | Rounded triangles with a soft falloff. |
| [Dreamy](#dreamy) | Round discs with faint rings, and a glow. |
| [Swirl](#swirl) | A background that turns around the centre. |
| [Soap bubble](#soap-bubble) | Discs with a bright ring. |
| [Creamy](#creamy) | Discs that fade towards the rim. |
| [Rain](#rain) | Water on the front of the lens. |

> [!NOTE]
> The presets are our own impression of a look, inspired by public descriptions and pictures. They are not measurements or copies of a lens. The lens names on this page only say what inspired a preset. They are trademarks of their owners, who have no connection with OpenDefocus and do not endorse it.

## Clean
A modern, well-corrected cinema lens. The discs are even and round, and every effect is off.

![Clean](../assets/lens_preset_clean.jpg)

## Anamorphic
Inspired by classic 2x anamorphic lenses, such as the Panavision C Series.

The highlights become narrow ovals: the [bokeh](./bokeh.md) has half its width. The [catseye](./non_uniform/catseye.md) cuts them towards the edges. A little [lateral chromatic aberration, bloom and vignetting](./post_effects.md) finish the look.

<div class="compare" data-before="Clean" data-after="Anamorphic">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_anamorphic.jpg" alt="Anamorphic">
</div>

## Golden age
Inspired by early cinema lenses, such as the Cooke Speed Panchro.

The front of the lens cuts the bokeh towards the edges ([catseye](./non_uniform/catseye.md)), and the discs have a slightly brighter rim. The corners go dark ([vignetting](./post_effects.md)). Some [astigmatism](./non_uniform/astigmatism.md), [axial aberration](./non_uniform/axial_aberration.md) and [diffusion](./post_effects.md) add to it.

<div class="compare" data-before="Clean" data-after="Golden age">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_golden_age.jpg" alt="Golden age">
</div>

## Seventies
Inspired by fast cinema lenses of the 1970s, such as the first Zeiss Super Speeds, whose blades give a rounded triangle.

The preset draws that shape with a [bokeh](./bokeh.md) of three rounded sides, bright in the middle with a soft falloff. It adds [catseye](./non_uniform/catseye.md), [bloom and vignetting](./post_effects.md).

<div class="compare" data-before="Clean" data-after="Seventies">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_seventies.jpg" alt="Seventies">
</div>

## Dreamy
Inspired by soft, glowing lenses of the 1970s, such as the Canon K-35.

The discs are round, with faint rings like an onion ([bokeh](./bokeh.md)). Bright lights glow and the contrast is low: [bloom and diffusion](./post_effects.md), with some [spherical aberration](./non_uniform/spherical_aberration.md).

<div class="compare" data-before="Clean" data-after="Dreamy">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_dreamy.jpg" alt="Dreamy">
</div>

## Swirl
Inspired by vintage photo lenses, such as the Helios 44-2.

The background turns around the centre of the image. The [catseye](./non_uniform/catseye.md) cuts the bokeh towards the corners, and [astigmatism](./non_uniform/astigmatism.md) stretches it along the circle.

<div class="compare" data-before="Clean" data-after="Swirl">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_swirl.jpg" alt="Swirl">
</div>

## Soap bubble
Inspired by old portrait lenses of the Petzval type.

Lights behind the focus become bubbles: each disc has a bright ring around it. This is a strong [spherical aberration](./non_uniform/spherical_aberration.md) and a thin ring in the [bokeh](./bokeh.md).

<div class="compare" data-before="Clean" data-after="Soap bubble">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_soap_bubble.jpg" alt="Soap bubble">
</div>

## Creamy
A modern lens with eight blades.

The discs fade towards their rim, so that the background melts together. The [bokeh](./bokeh.md) has a very soft edge, with a little [diffusion](./post_effects.md).

<div class="compare" data-before="Clean" data-after="Creamy">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_creamy.jpg" alt="Creamy">
</div>

## Rain
Not a lens, but the front glass of a lens in the rain.

Light spreads in the water on the glass ([wet lens](./wet_lens.md)), and the drops are small, soft discs ([water drops](./water_drops.md)). [Shimmer](./non_uniform/shimmer.md), [catseye](./non_uniform/catseye.md), [diffusion and bloom](./post_effects.md) are on too.

**Automatic Blur** of the drops is off here. Drops on the glass are so far out of focus that you would hardly see them. Change **Blur** if you render at another size: the preset is made for images about 1600 to 2000 pixels wide.

<div class="compare" data-before="Clean" data-after="Rain">
  <img src="../assets/lens_preset_clean.jpg" alt="Clean">
  <img src="../assets/lens_preset_rain.jpg" alt="Rain">
</div>

---

## What a preset sets
A preset sets everything on three tabs: Bokeh (**Filter Type** included), Non-Uniform and Post. What the look does not use goes back to its default.

It leaves these alone:

* [Focus tilt](./non_uniform/focus_tilt.md).
* [Eclipsed bokeh](./non_uniform/eclipsed_bokeh.md), which is about the objects in the shot and not about the lens.
* The time of the water drops and the wet lens, which follows the frame of your project.
* Everything on the other tabs: size, focus, depth, camera, iris, Highlight Boost and quality.

Good to know:

* A preset is applied only when you choose it. A project that you open keeps the values it was saved with.
* A parameter with an animation gets a key at the current frame, as when you move its slider.
* The plugin offers its changes to the host as one step to undo.

---

In Rust: `opendefocus::LENS_PRESETS`. In the viewer, the list is at the top of the Non-Uniform tab.
