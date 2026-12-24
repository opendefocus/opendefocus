# <i class="fa-solid fa-circle-half-stroke"></i> Inverse foreground
The **Inverse Foreground** parameter (Non-Uniform tab) is on by default. In front of the focus it turns the bokeh by half a turn, and applies the non-uniform effects inverted. This is caused by the way light rays work physically.

A bokeh with a shape of its own, such as a triangle, points the other way. A disc, or a bokeh with an even number of blades, looks the same after half a turn.

Catseye and Barndoors cut the bokeh from the other side, and [Astigmatism](./astigmatism.md) stretches it along the other axis.

In 2D mode the whole image counts as foreground for the effects. The shape of the bokeh stays as you made it, because a flat image has no side of the focus.

The **Inverse** checkbox on Catseye and Barndoors is a separate, per-effect option.

---

## Visual explanation
When adjusting the focus, you are adjusting the position where lights intersect, and form a sharp image at that location.

The point where the lines collide is the point of focus. Notice that once they collided, they still continue in a straight line. This causes the light rays to be in an inverse order.

This is exactly the reason why optical artifacts inverse in the foreground in contrast to the far field: the light rays are in inversed order.

## Example image
A bokeh with three blades, with the wizard in focus. The lights behind the wizard show the triangle upright. The lamp on the right stands in front of the focus, and its triangle is upside down.

![A triangular bokeh behind and in front of the focus](../../assets/inverse_foreground.jpg)
