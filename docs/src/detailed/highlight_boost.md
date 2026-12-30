# <i class="fa-solid fa-lightbulb"></i> Highlight boost
Highlight boost makes bright and clipped lights brighter before the blur, so that they turn into bright bokeh instead of grey smudges. You find it on the Defocus tab. It is off by default.

---

## Example of effect
The same frame blurred without the boost (left) and with it (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/highlight_boost_off.jpg" alt="Highlight boost off">
  <img src="../assets/highlight_boost_on.jpg" alt="Highlight boost on">
</div>

---

## Why is it needed?
A street lamp is easily a hundred times brighter than the wall next to it. A real lens spreads all of that light over the bokeh disc, and the disc is still bright.

A camera cannot record a value that high. Everything above its limit is clipped, so in the footage the lamp is just as bright as a white shirt. Spread that over a disc of a thousand pixels and almost nothing is left. The light was lost before the blur, so the blur cannot bring it back.

Highlight boost guesses the lost light: it lifts what is close to the clipping point. Renders and HDR footage with real light values usually do not need it.

---

## What do the parameters do?
### Amount
How much brighter small lights get. 1 doubles them, the default of 10 makes them eleven times as bright. The bigger the blur and the smaller the lights, the more you need.

![Amount at 5, 15 and 40](../assets/highlight_boost_amount.jpg)

### Threshold
The brightness above which the boost starts. The default of 0.8 only takes lights that are close to clipping at 1. Pixels up to the threshold do not change, and the full boost is reached at 1.25 times the threshold, so there is no hard edge. A low threshold also lifts dimmer things, like the lit windows here.

![Threshold at 0.1, 0.3 and 0.8](../assets/highlight_boost_threshold.jpg)

### Maximum
The boost never makes a pixel brighter than this (default 20), and it leaves pixels that are already brighter alone. Use it to keep the brightest lights under control.

### Adapt
How far the boost gives way on large bright areas. A small light loses nearly all its brightness when it is spread over the bokeh, so it needs the full boost. A lit window, the glow around a lamp or a bright sky fills the blur and loses almost nothing; boosted as much, it turns solid white. At the default of 1 such an area gets less than twice as bright. At 0 every highlight gets the full boost.

![Adapt at 0, 0.3 and 1](../assets/highlight_boost_adapt.jpg)

---

## Good to know
* Parts in focus keep their brightness. The boost fades in while the blur grows from half a pixel to 8 pixels, so a focus pull shows no jump.
* All colour channels get the same boost, so the hue stays. A light that was clipped to pure white stays white, as its colour is lost.
* It adds light on purpose, unlike [bloom](./post_effects.md), which spreads the light that is there.
* The values are linear. White shirts, skies and paper can be above the threshold too. **Adapt** keeps most of them in check. Raise the threshold, or mask them, when they still get too bright.
* The alpha channel does not change.
* It hardly costs time in Accurate. Unified draws every boosted light separately, so a large bright area with a lot of grain or texture can make it slow. Raise the threshold or use Accurate there.

---

## What happened to Gamma?
Older versions had a **Gamma** parameter that promised to boost highlights, but it never did anything. Highlight boost replaces it. Like blurring in a gamma space, it lifts small lights and spares large bright areas, but it keeps the midtones, the edges and the sum of overlapping lights right. Projects that used Gamma still open and render the same.

Python: `settings.defocus.highlight_boost`. Command line: the same name in the `--settings` JSON, for example `{"defocus": {"highlight_boost": {"enable": true, "amount": 15}}}`.
