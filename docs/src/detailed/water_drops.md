# <i class="fa-solid fa-droplet"></i> Water drops
Water drops puts rain on the glass in front of the lens. Each drop shows its own small, sharp view of the scene, upside down. When the glass is out of focus, the lights that the drops catch turn into discs in the shape of the bokeh.

---

## Example of effect
A village on a rainy night, with the focus on the glass: without water drops (left) and with them (right).

<div class="compare" data-before="Off" data-after="On">
  <img src="../assets/water_drops_off.jpg" alt="Water drops off">
  <img src="../assets/water_drops_on.jpg" alt="Water drops on">
</div>

Drops that run down the glass, land and dry up:

<video src="../assets/water_drops.mp4" controls="controls" width="100%" loop muted playsinline></video>

Drops while the focus moves from the lights to the glass. The scene gets more blurred while the drops get sharp:

<video src="../assets/water_drops_focus_pull.mp4" controls="controls" width="100%" loop muted playsinline></video>

The same night with the focus on the wizard. The drops are now far out of focus, and each spreads the lights it catches into a disc:

![Drops out of focus in front of the wizard](../assets/water_drops_out_of_focus.jpg)

---

## Why does it occur?
A drop of water is a tiny, strong lens. It shows its own small, upside-down view of the scene. That view is so small that it looks sharp, also when the scene itself is out of focus for the camera. The middle of a drop looks almost straight ahead, and the edge looks far to the side. At the rim the surface is so steep that it reflects the light back, so no light from the scene comes through. That is why a drop has a dark outline, and why a drop in a dark part of the picture sparkles with lights that are somewhere else.

How this looks depends on where the lens focuses:

* **Focus on the glass.** The drops are sharp, and the world behind them is a blur of lights. This is the look of a rainy window at night.
* **Focus on the scene.** The drops are so close to the lens that they are far out of focus. You no longer see the drops themselves. But the small image of the sun or a lamp in each drop spreads into a full disc, in the shape of the aperture. This is the look of spray on the lens in a shot against the light. Without bright lights in the shot you hardly see anything, as with a real lens.

The drops follow the focus of your shot by themselves, so you do not have to animate them. To set their blur by hand, turn **Automatic Blur** off.

---

## What do the parameters do?
### Amount
How many drops lie on the glass. Here 0.1, 0.4 and 1:

![Amount at 0.1, 0.4 and 1](../assets/water_drops_amount.jpg)

### Size
The radius of the largest drops, as a share of the frame width. Most drops are much smaller. Here 0.006, 0.015 and 0.04:

![Size at 0.006, 0.015 and 0.04](../assets/water_drops_size.jpg)

### Fine drops
How many small drops there are between the large ones. Here 0, 0.5 and 1:

![Fine drops at 0, 0.5 and 1](../assets/water_drops_fine_drops.jpg)

### Irregularity
How far the outlines of the drops stray from round. Clean glass gives round beads, and dirty glass gives odd shapes. Here 0, 0.5 and 1:

![Irregularity at 0, 0.5 and 1](../assets/water_drops_irregularity.jpg)

### Running drops
How many drops run down the glass. They stop and go, wipe the drops in their way and leave a trail of small beads. At 0 no drop runs. Here 0, 0.4 and 1:

![Running drops at 0, 0.4 and 1](../assets/water_drops_running.jpg)

### Speed
How fast the drops run, land and dry up. 1 looks real at 24 frames per second. At 0 all drops stand still.

### Direction
The direction in which the drops run, in degrees. 0 is straight down, and positive values are to the left. Use it for a tilted camera, or for wind. The whole glass turns with it.

### Refraction
How strongly the drops bend the view, as a share of half the frame diagonal. With a low value drops are hard to see and only catch what is near. With a high value they catch lights from far away and have thicker edges. Here 0.08, 0.35 and 1:

![Refraction at 0.08, 0.35 and 1](../assets/water_drops_refraction.jpg)

### Color fringes
Water bends blue light more than red light, so a drop spreads the colors of a light like a prism. Real water has about 0.02. The default is stronger, because the fringes are thin. Here 0, 0.08 and 0.25:

![Color fringes at 0, 0.08 and 0.25](../assets/water_drops_dispersion.jpg)

### Dark edges
How dark the rims of the drops are. 1 is a real drop, whose rim only shows a faint reflection. Here 0, 0.4 and 1:

![Dark edges at 0, 0.4 and 1](../assets/water_drops_edges.jpg)

### Automatic Blur
On by default. The drops are blurred as much as the focus would blur a pane of glass in front of the lens. The drops take the shape and the lens effects of your bokeh, upside down like anything else in front of the focus (see [Inverse foreground](./non_uniform/inverse_foreground.md)).

* **With depth**, the drops get the same blur as anything in your scene at **Distance** would get, limited by **Max Size**. When you focus closer, they get sharper.
* **With depth that holds blur sizes** (math set to Direct), the focus is not known, so the drops get **Max Size**.
* **Without depth (2D)**, there is no focal plane. A sharp scene gives soft drops, with a blur of 1/48 of the frame width (40 pixels at 1920). The blur of the drops goes down as **Size** goes up, and they are sharp from a Size of 1/48 of the frame width.

### Distance
How far the wet glass is from the camera, in the same units as your depth. The default is 0.1, which is 10 cm when your scene is in metres; use 10 for a scene in centimetres. Only used with depth and **Automatic Blur**.

### Blur
With **Automatic Blur** off, you set how far the drops are out of focus, as a radius in pixels like **Size** on the Defocus tab. Here 3, 10 and 40:

![Blur at 3, 10 and 40](../assets/water_drops_blur.jpg)

### Brightness
Gain on the light in the drops. 1 is what a real lens does. The sun is thousands of times brighter than the sky, but most footage clips it at a fraction of that. When the discs around it are too faint, a higher brightness brings them back.

### Seed
Every seed gives other drops.

![Three seeds](../assets/water_drops_seed.jpg)

### Map
Lets you decide with an image where the water is. Connect the image to the **WaterMap** input and choose what it does:

* **None** (default): the image is not used.
* **Where Drops Land**: white has as many drops as the settings give, black has none, and grey something in between. Drops stay whole at the border. When an animated map turns dark, the drops under it shrink away.

  Here a wiper has just cleared the glass, with the map on the left:

  ![A map of a wiped arc, and the drops around it](../assets/water_drops_map_place.jpg)

* **Own Drops**: the image is the water itself, and the random drops are gone. The value is the height of the water: black is dry glass, and white is as high as the radius set by **Size**. **Refraction**, **Color fringes**, **Dark edges**, **Brightness** and the blur work as they do on the random drops. The other settings do nothing.

  Here a heart and beads, painted as a height:

  ![A height map of a heart and beads, and the water it makes](../assets/water_drops_map_own.jpg)

The first channel of the image counts. In the plugin the map lines up with the Source pixel by pixel, so use the same format. On the command line and in Python it covers the whole frame, at any resolution.

For **Own Drops**:

* Only the slope bends light. A flat white shape is a pane of water that bends nothing, so give your shapes round sides that get steep at the edge.
* Use a 16-bit or floating point image. The 256 steps of an 8-bit image show as terraces in the water.
* A higher **Size** makes the same map steeper, and so the bend stronger.

---

## Recipes

| Look | Size (Defocus tab) | Automatic Blur | Blur | Drop size | Amount | Running drops |
| --- | --- | --- | --- | --- | --- | --- |
| Rainy window at night | 40 or more | off | 0 to 3 | 0.015 | 0.4 | 0.3 |
| Spray on the lens against the sun | 0, or your own | on | (automatic) | 0.012 | 0.1 | 0 |
| Fog of fine droplets | 40 or more | off | 0 to 3 | 0.005 | 1 | 0 |

The rainy window and the fog put the focus on the glass, so they set the blur by hand. Spray on the lens is far out of focus by itself when the focus is on the scene: with depth and a **Max Size** of 30 or more, or in 2D at a **Size** of 0. In 2D with a **Size** of your own, turn **Automatic Blur** off and set **Blur** to 30 or more.

---

## Good to know
* The drops follow the frame number: frame 100 always looks the same, whichever frames you render before it. In the plugin this is the time of the host. On the command line and in Python, set `frame` for every frame.
* The drops show the picture as it was before the blur. They lie over the blurred picture, before lateral chromatic aberration, diffusion and bloom. Where there is no drop, the picture does not change, and neither does alpha.
* The drops can only show what is inside the frame.
* Discs of the scene and drops that are both out of focus are blurred one after the other. Drops inside such a disc are therefore a little softer than in a real lens.
* The drops look the same in a proxy as in the full frame.
* Sharp drops take about 20 ms in a 1080p frame on an M1 Max. Drops that are out of focus are rendered a second time, which takes about as long as a blur of that size.

Python: `settings.post.water_drops`, with the image of the map in `render(water_map=...)`. Command line: the same name in the `--settings` JSON, for example `{"post": {"water_drops": {"enable": true, "auto_blur": false, "blur": 40}}}`, with the image in `--water-map`. In the settings `map` is 1 for Where Drops Land, which an image selects by itself, and 2 for Own Drops.
