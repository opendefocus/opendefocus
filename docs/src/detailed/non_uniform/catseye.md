# <i class="fa-solid fa-cat"></i> Catseye

Catseye is a non uniform lens artifact that creates "cat-eyed" bokeh shapes at the edge of your image. Besides catseye, it is also called *swirly bokeh*, *mechanical vignetting* and *optical vignetting*.

---

## Example image of effect
Take a closer look at the edges of the image. Compare the center bokeh to the edge and notice how it gets the cat-eyed shape.

![Catseye example](../../assets/catseye.jpg)

---

## Why do they occur?
This is a combination of the type of lens used and the angle of the light rays entering the lens. Best example is by looking at a real lens.

![Straight](../../assets/catseye_straight.jpg)
![Tilted](../../assets/catseye_tilted.jpg)

> Imagine the point of the photo is a lightray entering the lens. Look at how the shape of the circle changes when looking at an angle at the lens. There is a portion of the lens which is not visible anymore.

---

## Where does it start?
On many lenses the bokeh stays round over a large part of the image, and only the outer part gets cat-eyed. **Start** and **End** set that range, as a distance from the lens centre: 0 is the centre and 1 the corners.

* Up to **Start** the bokeh is whole.
* From **End** on the catseye is as strong as **Amount** sets it. In between it grows evenly.
* With **End** at or below **Start** it begins at once, as if something in the lens suddenly gets in the way.

Both are 0 by default, so the catseye grows from the centre. The same lights with that (left), and with a **Start** of 0.5 and an **End** of 1 (right):

![Catseye from the centre, and from halfway](../../assets/catseye_range.jpg)

---

## What about the f-stop?
The barrel only cuts the bokeh while the lens is wide open. Stop the lens down, and the smaller opening of the iris lies free of the edges of the barrel. With **Iris** on, the catseye fades this way by itself. See [Iris](../camera_input.md#iris).
