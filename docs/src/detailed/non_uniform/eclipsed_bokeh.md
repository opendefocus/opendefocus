# <i class="fa-solid fa-moon"></i> Eclipsed bokeh
The **Eclipsed Bokeh** parameter (Non-Uniform tab) lets blurred foreground objects cut into the bokeh of the background. It is off by default and needs a depth map: it has no effect in 2D mode.

---

## Example image of effect
Reeds close to the camera, in front of the lights of a village. Without eclipsed bokeh the blurred reeds only darken the bokeh behind them. With it, the reeds cut into the bokeh, and you see their shape in the discs.

<div class="compare" data-before="Off" data-after="On">
  <img src="../../assets/eclipsed_bokeh_off.jpg" alt="Eclipsed bokeh off">
  <img src="../../assets/eclipsed_bokeh_on.jpg" alt="Eclipsed bokeh on">
</div>

---

## Visual explanation
Every point of a bokeh is a different light ray through the lens. A foreground object in front of the highlight blocks some of those rays and lets the others pass, so the bokeh loses the blocked part and keeps its full brightness in the rest. Think of a street light behind a fence, or a highlight at the edge of someone's shoulder.

Without this parameter the blurred foreground covers the whole bokeh evenly: it gets dimmer, but keeps its shape.

## Good to know
* The shape and size of the cut follow from the depth map. There is nothing to adjust.
* It works with every bokeh shape and together with the other non uniform effects, in both Fast and Accurate.
* A foreground that is half transparent hides half of the light.
* It takes longer to render where blurred foreground objects are in front of a blurred background.
* Light that passes a foreground object comes from what is behind it, which is not in the image. OpenDefocus fills that in from the surrounding background. Deep inside the edge of a strongly blurred foreground there is not enough of it, and the effect fades out.
