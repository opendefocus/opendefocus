# <i class="fa-solid fa-moon"></i> Eclipsed bokeh
The **Eclipsed Bokeh** parameter (Non-Uniform tab) lets blurred foreground objects cut into the bokeh of the background. It is off by default and needs a depth map: it has no effect in 2D mode.

---

## Example image of effect
City lights behind a blurred railing. Without eclipsed bokeh the railing only darkens the bokeh behind it. With it, the railing cuts into the bokeh: where a rail or post passes in front of a light, its bokeh becomes a half moon, and lights just above or below a rail show on both sides of it.

![Eclipsed bokeh off](../../assets/eclipsed_bokeh_off.jpg)
![Eclipsed bokeh on](../../assets/eclipsed_bokeh_on.jpg)
> Eclipsed bokeh off (first image) and on (second image).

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
