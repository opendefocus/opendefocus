# <i class="fa-solid fa-wand-magic-sparkles"></i> Lens presets
A lens preset sets many effects at once, so that you have a look to start from. Each one follows a kind of lens that is used on films.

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

The presets follow public descriptions and pictures of these lenses, not measurements. The names belong to their owners, and OpenDefocus has no connection with them.

## Clean
A modern, well-corrected cinema lens. The discs are even and round, and every effect is off.

![Clean](../assets/lens_preset_clean.jpg)

## Anamorphic
2x anamorphic lenses such as the Panavision C Series, in use since 1968. Their maker lists Licorice Pizza and No Time to Die among the credits.

The highlights become narrow ovals: the [bokeh](./bokeh.md) has half its width. The [catseye](./non_uniform/catseye.md) cuts them towards the edges. A little [lateral chromatic aberration, bloom and vignetting](./post_effects.md) finish the look.

![Anamorphic](../assets/lens_preset_anamorphic.jpg)

## Golden age
The Cooke Speed Panchro, made from the 1920s to the 1960s. A rental site names Carol and Whiplash among its films.

The front of the lens cuts the bokeh towards the edges ([catseye](./non_uniform/catseye.md)), and the discs have a slightly brighter rim. The corners go dark ([vignetting](./post_effects.md)). Some [astigmatism](./non_uniform/astigmatism.md), [axial aberration](./non_uniform/axial_aberration.md) and [diffusion](./post_effects.md) add to it.

![Golden age](../assets/lens_preset_golden_age.jpg)

## Seventies
The first Zeiss Super Speeds. Their nine blades give a rounded triangle.

The preset draws that shape with a [bokeh](./bokeh.md) of three rounded sides, bright in the middle with a soft falloff. It adds [catseye](./non_uniform/catseye.md), [bloom and vignetting](./post_effects.md).

![Seventies](../assets/lens_preset_seventies.jpg)

## Dreamy
The Canon K-35 of the 1970s, seen in Aliens (1986) and American Hustle (2013).

The discs are round, with faint rings like an onion ([bokeh](./bokeh.md)). Bright lights glow and the contrast is low: [bloom and diffusion](./post_effects.md), with some [spherical aberration](./non_uniform/spherical_aberration.md).

![Dreamy](../assets/lens_preset_dreamy.jpg)

## Swirl
The Helios 44-2, a still lens. It was used on Dune: Part Two.

The background turns around the centre of the image. The [catseye](./non_uniform/catseye.md) cuts the bokeh towards the corners, and [astigmatism](./non_uniform/astigmatism.md) stretches it along the circle.

![Swirl](../assets/lens_preset_swirl.jpg)

## Soap bubble
Old and new lenses of the Petzval type.

Lights behind the focus become bubbles: each disc has a bright ring around it. This is a strong [spherical aberration](./non_uniform/spherical_aberration.md) and a thin ring in the [bokeh](./bokeh.md).

![Soap bubble](../assets/lens_preset_soap_bubble.jpg)

## Creamy
A modern lens with eight blades.

The discs fade towards their rim, so that the background melts together. The [bokeh](./bokeh.md) has a very soft edge, with a little [diffusion](./post_effects.md).

![Creamy](../assets/lens_preset_creamy.jpg)

## Rain
Not a lens, but the front glass of a lens in the rain.

Light spreads in the water on the glass ([wet lens](./wet_lens.md)), and the drops are small, soft discs ([water drops](./water_drops.md)). [Shimmer](./non_uniform/shimmer.md), [catseye](./non_uniform/catseye.md), [diffusion and bloom](./post_effects.md) are on too.

**Automatic Blur** of the drops is off here. Drops on the glass are so far out of focus that you would hardly see them. Change **Blur** if you render at another size: the preset is made for images about 1600 to 2000 pixels wide.

![Rain](../assets/lens_preset_rain.jpg)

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
