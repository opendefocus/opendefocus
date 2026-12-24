# The header film

The film at the top of the README is an example in the repository, so you can render it yourself, change the lens or use it as a test scene.

<picture>
  <source media="(max-width: 768px)" srcset="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header_mobile.avif">
  <img src="https://raw.githubusercontent.com/opendefocus/opendefocus/main/resources/header.avif" alt="A wizard on a pier in a thunderstorm, with the focus moving from the logo to the wizard and to the village behind">
</picture>

You need [Rust](https://rustup.rs) and a GPU. Render one frame, here the lightning out of the staff:

```sh
cargo run --release -p opendefocus --example header -- --frames 96
```

The picture is `header-frames/0096.png`. Without `--frames` you get all 288 frames.

| Option | What it does |
| --- | --- |
| `--frames 96` or `--frames 0..288` | Renders one frame, or a range. |
| `--scale 2` | Renders larger, here 2560 by 960 pixels. |
| `--fast` | Renders in Unified instead of Accurate. |
| `folder` | Writes the pictures there instead of in `header-frames`. |

On an Apple M1 Max a frame takes 3 to 18 seconds in Accurate and up to 4 seconds with `--fast`: the farther the lights are out of focus, the longer.

Turn the frames into a video with [FFmpeg](https://ffmpeg.org):

```sh
ffmpeg -framerate 24 -i header-frames/%04d.png -pix_fmt yuv420p -crf 16 header.mp4
```

## What does what

A small GPU program draws the scene sharp, together with the distance of every pixel. OpenDefocus photographs it: the depth of field, the bokeh with its catseye and shimmer, the colour fringes, the water on the lens, the glow and the vignetting. Only the falling rain, the logo and the colour grading are laid over that afterwards. The logo goes out of focus with OpenDefocus too.

To try another lens, change the settings in [`lens.rs`](https://github.com/opendefocus/opendefocus/blob/main/crates/opendefocus/examples/header/lens.rs). The camera and the focus are in [`motion.rs`](https://github.com/opendefocus/opendefocus/blob/main/crates/opendefocus/examples/header/motion.rs).
