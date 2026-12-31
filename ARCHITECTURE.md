# Architecture: adaptive GPU renderer

Why the renderer is built the way it is: stages, invariants, buffer layouts,
failure modes and lessons from measured regressions. The rules that follow from
it are summarised in [AGENTS.md](AGENTS.md#renderer-rules); verification is in
[TESTING.md](TESTING.md).

All public scene rendering uses the Adaptive WGPU pipeline. Initialization and rendering errors are returned without switching to another algorithm. There is no Legacy algorithm selector, CPU renderer, or runtime algorithm fallback. WGPU owns adapter selection, including its fallback adapter. Tests compare GPU output with small analytic references (disc coverage, pyramid averages), never with a CPU renderer.

## Stages

`WgpuRunner::classify_tiles` accepts linear premultiplied RGBA32F, signed CoC in full-resolution pixel-radius units, the original-frame origin, and the maximum radius. Its 16×16 grid stays aligned to global coordinates, including cropped and odd-sized frames. Eleven fields describe each tile's CoC, alpha, luminance, contrast, highlights, reason bits, class, and adjacent CoC step. Reason bits are depth=1, alpha=2, highlight=4, texture=8; classes are sharp=0, smooth blur=1, detail=2. The overlay is diagnostic and does not alter rendering.

`prepare_adaptive_layers` takes an explicit `CocPolarity` and produces separate near/far premultiplied color, CoC and geometric validity. Background continuation uses bounded nearest-seed searches. The continued colour fades out over the last quarter of the reach, so a continuation seen through a thin, defocused near layer does not end in a line. A hidden pixel blends, by inverse squared distance, the far and near seeds that it and its eight neighbours at its seed distance found, fading each out over the last quarter of its reach and between one and three times the nearest seed distance (a shorter relative reach brought the cells back; none drew a distant surface as a faint band): copying the nearest seed alone drew its Voronoi cells as hard blocks under a thin blurred foreground, sharp where the seed was focused. A seed continues without highlights smaller than the distance (`seed_color`): a small light beside a silhouette otherwise fills its whole cell and shows as a glowing fan. The limit is the second highest value around the seed, since the highest may be another light, and is taken closer by where the background is a narrow gap. Exact streaming halos add that reach. Of the far seed and the near one the nearer is used: preferring the near seed within its reach switched plates at that reach and drew a line in a blurred foreground above a focused row. Near seeds lie on surfaces in focus or in front of it, one pixel from a silhouette whose CoC is larger by more than `NEAR_STEP` and `NEAR_STEP_SHARE` (or in exact focus), and serve only pixels with such a larger CoC: with exact focus as the only near seed, a surface vanished behind a blurred silhouette the moment a focus pull brought it in front of the focus. Continuing it is not enough once it is blurred itself: gathered in one layer with the foreground, it ended the foreground's blur in a hard line at the silhouette. Beside such a silhouette it therefore moves to the far layer (`beside_silhouette`), fading in between a CoC of 1 and 2 px and out over the last quarter of the distance at which both blurs meet, at most the largest radius that tiles are padded for. Every limit of that share is gradual, and it is the largest of the shares that the pixel and eight around it give: a single pixel that stayed in front among pixels that moved lost the light around it and drew a dark dot. For this a pixel keeps a third seed, on its own surface (`OWN_SEED`), apart from the near seed on a surface that it hides; one seed for both left nothing behind pixels that found their own surface first. The pixels right beside the silhouette take the colour of their seed (`clean_near_color`), as an antialiased edge there drew a line. A surface that runs through the focal plane (its CoC is linear across the seed, extrapolates to the pixel and reaches the focal plane past the seed) hides nothing, so it continues as its own colour without highlights, blurred at most as far as the crossing; copying its focused row under its own blur drew sharp blocks below the focal plane, and a wider disc would bleed into the focused row. The CoC is compared at every pixel across the seed: a thin strip near the focus between a blurred foreground and a far background has three values on a line too, but in two jumps, and taken for a slope it drew hard blocks of the foreground's colour at the strip's ends. It extends visible surfaces; a single flattened image cannot reveal hidden geometry.

Far pixels beside a silhouette are split by their colour before that (`edge_mixture`). An antialiased edge, a soft plate or a depth that misses the colour by a pixel leaves colour of the surface in front on pixels with the background's CoC, and one such row spreads into a glow as wide as the background's blur. Up to 3 px from a surface in front, a pixel whose colour lies between that surface and the background gives its share to the near layer, as coverage of a sharp pixel, and the rest to the far layer; dropping the share instead kept whole pixels only and drew the silhouette as stair steps. The colour of that share comes from the pixel's `mixture_share`, not from the coverage, which is lower where the mixture is uncertain: the difference stayed in the pixel as a bright dot. Mixed pixels are no far seeds either. What keeps it off other content: the depth levels off on both sides within 7 px (a slanted surface through focus rises evenly), the pixel itself lies on the step (a bump of half a pixel in the CoC of the surface in front, a few pixels from the silhouette, gave its neighbour the background's colour and drew bright dots along it), the direction is that of the summed CoC rise (the steepest single direction left notches sideways), and the residual from the line between both colours is relative to the pixel's own brightness (relative to the line, everything beside a bright light counted as a mixture and repeated the light). A surface darker than the background leaves no glow, so there only the antialiased pixel itself is split; a wider band pulled brighter objects of the background to the silhouette. Such a pixel also counts as background when one of its three outward neighbours has the same colour: where an edge inside the background crosses the silhouette, its darker side looks like a mixture of the subject and the brighter side, and comparing only straight outward left specks there. The opposite mismatch, background in focus inside a depth outline that is too large, is left alone: its colour does not tell it from a dark rim. A subject that is itself blurred by 1 to 3 px behind the focal plane can keep a faint line along a filtered depth edge.

A sharp surface in front has a second half to that: its own pixels at the silhouette are up to half background, and drawn opaque they showed the stair steps of the depth in front of a light. `compose_edge_shape` splits them, and takes the coverage from the colour where that is a mixture of both surfaces. Where the colours are alike, or the picture has the same steps as the depth (no mixed pixel on the front side of a slanted edge), it takes it from the shape: the area under a line through the middles of the stair steps, as morphological antialiasing does, up to 16 px along the edge. Only steps that go the same way at both ends count, so corners, bumps and straight edges keep their shape. The depth itself is never blended, as no surface lies between both. It stops at a CoC of half a pixel in the surface in front: from there its blur smooths the steps, and a sharp share on top of that stood out as a row of dots. On the far side the shape only adds coverage where the colour tells nothing, as `edge_mixture` already left out what is background. Horizontal and vertical steps of one pixel are the same corner of the same line, so their areas do not add up; those of both sides of a thin line do.

`build_adaptive_pyramid` averages each layer separately. CoC averages only valid pixels within that layer. Each texel of a floor-sized mip level weighs the four rows and columns from one before its own two on with the [1 3 3 1] tent, taps beyond the level dropping out, so odd trailing rows and columns reach the final texel. The tent keeps the centre of whatever it averages: a 2x2 box moved anything smaller than a mip texel to the texel centre, and the sampled gather drew a small source's blur up to a pixel off Accurate's, depending on where it fell on the half-size grid.

Accurate integrates exact source-pixel weights through conservative integral trees. Fast uses a fixed sample budget and renders at half resolution (`worker/adaptive_render/half.rs`): the source is averaged on the global 2x2 grid and the CoC weighted by brightness, so a one-pixel highlight keeps its own blur, the shared pipeline runs with halved lens centre, resolution and size, and the result is upsampled with bilinear weights scaled by how close each half-size pixel's blur is to the full-size pixel's: plain bilinear spread a sharp point into the blurred background around it and blurred focused edges. The upsampled render gets back the source detail the half size lost (source minus its 2x2 average) in the share a disc of the pixel's CoC passes at those frequencies, where the half-size render did not change it (a ramp that ended at radius 2 kept one-pixel stripes too sharp near focus and then cut them off), bounded by the front transmittance that the sampled gather writes to its fifth output slot, so sharp surfaces stay sharp: a blurred foreground over a textured surface can match the 2x2 average, and the change test alone kept harsh 1 px segments of the focus row under it (focal 18.70). Small pixels far brighter than their neighbours are removed from the half-size gather and drawn as exact discs into the full-size result (`worker/adaptive_render/scatter.rs`); where more than 64 to 128 of them share one disc (as many more as the disc is larger than a radius of 32 half-size pixels, because the samples lie farther apart there and drew a dim window as a mesh) the gather takes them over (`scatter/crowd.rs`), as no disc is visible there while each costs time, and it gets their light spread over 3x3 pixels, because samples that hit or miss single bright pixels gave a fine texture; only their colour moves, as their alpha drawn as a sharp disc did not cancel the alpha the normalised gather lost over its soft kernel (alpha 0.96 to 1.08 around a highlight on an opaque surface), centred on the brightness-weighted centre of their 2x2 block, because a sampled gather hits them with few samples and shows spiral ribs, and a disc drawn at half size and upsampled had a rim about a pixel soft and sat up to half a pixel off. A light of up to eight half-size pixels, such as a lit window, is drawn as discs too, down to a fifth of the brightness that a point needs (`around_light`): at a large blur the samples read texels of several pixels, and a cut disc or a thin ring came out as squares (6 % off Accurate for a window under catseye and astigmatism, 0.9 % as discs). Its discs overlap, so one per 2x2 block is enough, which took half of their cost away. A pixel belongs to such a light when two pixels beside it have half of its brightness: the pixels of an uneven bright lamp differ enough to pass for points, and counted as a crowd the lamp went back to the gather. The gather divides each pixel by the weight of the sources that reach it, and beside the frame edge part of them is missing, which brightened a light's disc there by up to four times. `frame_edge.rs` therefore extends every side of the frame by the reach of the largest disc near that side, counting discs up to twice their reach away because the front coverage is weighed over a disc as large as the largest that arrives, before either quality plans anything (only on the sides the requested region comes near; on every side with astigmatism, whose warp has no local reach). The CoC of the border continues the slope at the edge, as far as it is gradual, because a mirrored slope has a kink there: the density of the discs is wrong beside it, and a light in water at the bottom of the frame came out 18 % too dark. The extension mirrors the frame, so surfaces look as they did when the gather assumed more of the same, but leaves out lights that fill less than a quarter of their disc: mirrored whole, a light would draw a second disc over its own, and repeating the edge row instead turned a dark or bright border into a wide rim. `FrameGeometry::image` is what the caller's image covers, `full` the extended source. The discs are drawn on the GPU (`runners/wgpu/discs.rs`, `measure_discs` and `draw_discs` in the gather shader) with the gather's own weight function, so every aperture and lens effect shapes them alike (a filter image is rebuilt at full size for it, as the half-size one has half the texels). `measure_discs` sums the weights of each disc, also outside the frame, and divides its light by the sum; a disc of more than 256 pixels across is sampled with every row shifted from the one before, as an unshifted grid was up to 15 % off for a disc that astigmatism squeezes to a line, and one of 128 samples 0.4 % for a hard edge. `draw_discs` lists the discs per tile of 32 pixels, reads how far each reaches from the host (`scatter.rs`, `reach`, which must cover every lens effect), and works in bands of rows, because macOS aborts submissions of more than about 0.6 s. The CPU version of these shapes took 1.9 s of a browser's single thread for a night scene of 1280x480. The channel radii of axial aberration come from `ConvolveSettings::axial_radii`, which also derives the per-sign channel scales of the lens uniform that the shader's `axial_radii` multiplies a CoC by (choosing the offsets on the GPU for every source cost 14 % of a unified and 15 % of an Accurate frame with axial aberration); each disc keeps its energy where Accurate's normalised gather gains or loses some under cut shapes. A background disc is hidden where an in-focus or barely blurred nearer surface covers it and, tested on its own ray, behind a less blurred far surface (the far occlusion). Behind a blurred foreground it is dimmed by the front transmittance, as the gather composites the layers, or cut per ray by the eclipse: hiding it there cut the disc along the silhouette; a foreground disc belongs to the front layer, in which no near source hides another, so it is never hidden (a highlight on the floor at focal 18.70 lost its lower half to the nearer floor). Every pixel of the sampled gather takes the 256-point detail pattern: over a wide blur the 64-point smooth pattern's samples lie a fifth of the radius apart, and texture the classifier calls smooth aliased into blotches (1.3 % mean, 12.6 % largest error against Accurate in 2D at size 100, against 0.33 % and 5.4 %). A sample reads each layer mip in that mip's own coordinates (`level_uv`): a mip texel averages the 2^level pixels from its corner on, and the last texel of an odd side the leftover row as well, so in frame coordinates the coarse mips sat up to 12 pixels off at the bottom of a 540-row frame and wide blurs drifted from Accurate towards the bottom of the frame. Far gathers use area-distributed positions, and the probe disc around the destination (at most a quarter of the far radius) is sampled separately with the smooth pattern, because inverse-square weights let the least blurred sources near the destination dominate and a wide pattern gave them a few filtered samples. Near gathers include a radial Jacobian. With the inverse-foreground bokeh shape Accurate shifts every plain foreground disc by its phase (`disc_phase`, 2 / filter resolution of the radius, 0.78 px at a radius of 100), the legacy convention: the near sample pattern is centred on the shifted disc and the highlight scatter shifts its plain discs the same way, as the half-size gather and the plain discs left it out and switching between the qualities moved near blur and highlights by up to 1.6 px. Custom RGBA apertures use their mip hierarchy, and have no phase: `aperture_turn` reads them turned by half a turn in front of the focus, as the rays have not crossed yet. A 2D frame has the sign of the foreground for the effects but lies on no side of the focus, so there the image stays as it was drawn. Spatial lens effects retain Legacy's coordinate, inversion, and axial-channel conventions, except two of astigmatism. Its warp turns with the direction of the source from the lens centre, so every source's disc is an ellipse centred on it (`astigmatic_warp`): Legacy took the destination's direction, which changed across a disc near the centre and gave it a pinwheel shading, a seam along the centre row and a bright centre pixel. The warp is one dot product with that direction, and node bounds divide the exact numerators `k (P x d)` and `k (P + d) . d` by the range of `|P + d|` (P the destination from the centre, d the distance box): bounding the direction and the distance apart cost 10 % of an Accurate frame, and the per-source warp still costs 15 % of an Accurate and 3 % of a Unified frame with astigmatism. The squeezed ellipse is smaller than the plain disc and the gather does not weigh it by its area (#297). Negative astigmatism: Legacy negated the warp, which stretched the disc without bound towards the frame edge (past the max radius at -0.25, folded at -1.25), so a negative amount warps as the positive one conjugated by a quarter turn and squeezes the other axis. Its sign is the specialized flag `ASTIGMATISM_TURNED`, because read from the uniform the axis swap in every warped sample cost 6 % of an Accurate frame. Axial aberration gives each colour channel its own kernel, smaller than alpha's, so the gathers composite their layers per channel (`channel_alpha`): each channel is renormalised by, and hides what lies behind it by, its own alpha, alpha's density over its own coverage. With one alpha for all channels a uniform surface turned warm in front of the focal plane. The sampled gather mixes far CoCs by brightness as well, between texels and between mip levels (`far_light` in `adaptive_pyramid.wgsl`): a lamp takes most of the mixed colour, and with an even mix of the CoCs its light landed in rings of dots around its disc, up to the blur of the background. The light is divided by the area of the disc (`far_density`), as a lamp in front of a wall that is blurred more fills a smaller disc: by brightness alone a dim lamp still drew specks. The disc counts as at least 12 half-size pixels in radius, or a sharp surface gives its CoC to all beside it.

Fast also renders the tiles that the half-size render gets wrong with Accurate's exact gather at full resolution (`worker/adaptive_render/exact_regions.rs`), on its own thread beside the half-size render, and blends them in over a 16 px feather. The half-size render submits its first preparation and gather before the exact render submits its own (`runners/wgpu/turn.rs`): it still has to upsample and draw highlights on the host afterwards, and a frame took 14 ms longer whenever its gather finished last. A tile is hard when it holds a depth edge whose less blurred side is under 16 px of CoC, when it is in focus and a source blurred by more than 3 px reaches it, or when its largest blur is between 1 and 5 px: those are the occlusion edges, focus transitions and small discs where half-size sampling showed visible errors (a disc of radius 2 to 4 px is one or two half-size pixels wide, and a point moved to its 2x2 block's centre), while edges between two strongly blurred layers carried none on the scene fixtures. The selection reads only the CoC, so it needs no Fast render first. Tiles and their 8 px quadrants follow the global grid, so stripes and ROIs select the same tiles as the whole frame, and the exact gather writes only the quadrants within the feather (tile-class bits 26 to 29 mark the rest) and still integrates every source pixel of its block. Outside the hard tiles, where the exact render fades out, the gather writes only the pixels at even coordinates (tile-class bit 30), with the invocations of each such tile's first quadrant remapped onto them so that the SIMD groups that work stay full; skipping odd pixels in place cost as much as gathering them. The blend gives the other pixels the exact render's difference from the half-size render, interpolated from their gathered neighbours and kept between the pixel's own value and the exact ones around it, so they keep the half-size render's detail (without that limit, speckles of the half-size render beside sparks far brighter than 1 pushed dark pixels below zero): on render3d this saved 5 to 23 ms a frame (most with lens effects, whose exact walks cost most) and moved no score against Accurate by more than 0.03 % of pixels over 8/255. The half-size render also covers a one-pixel ring around the requested region for those neighbours, which is put back afterwards. Focus repair leaves crossings alone that would read a pixel the gather skipped. Astigmatic frames that need streaming keep the half-size render alone.

## Native shaders

The authored WGSL sources live in `crates/opendefocus/src/kernel/shaders/` and are embedded through constants in the renderer's private kernel module. Preparation, classification, pyramid reduction, packing, convolution, focal/bokeh preview rendering, and the lateral aberration, diffusion and bloom post pass all use native WGSL. `cargo xtask --compile --gpu` validates all seven sources with Naga on stable Rust. There is no runtime SPIR-V generation or interpreter. Rust constructs resources, CoC/aperture inputs, bounds and packed trees; all convolution runs on the GPU.

Convolution has sampled and exact entry points; Accurate dispatches a far occlusion entry point before the exact one. Sampled gathers, and exact gathers that are not the plain circle, are compiled once per combination of lens feature switches (simple disc, inverted foreground, non-uniform effects, axial aberration, catseye, astigmatism, barndoors): those flags are pipeline constants, so the driver drops the paths of disabled features. Options within a feature stay uniforms and do not compile another pipeline. The streamed Accurate gather is specialized the same way. Compiling holds up the first frame, so whoever first needs the sampled gather also starts the pipelines that Unified needs after it, and a render those of its lens effects, each on its own thread (`compile_ahead`); a render that needs one before it is done waits for it. The last runner of a device joins the threads, because a host may unload the plugin next. `is_compiling_shaders` lets front ends say why they wait. Block and streamed gathers share the disk, potential and local walks, which take the origin and extent of the bound tree: the whole frame, or one source chunk. Exact plain circles use a compile-time specialization and preorder subtree ends. When Accurate uses a plain circle, the radius exceeds two pixels, and at least half of valid near-layer entries equal the radius cap, a fused specialization walks the near tree once for front radiance and cap-potential occupancy. It skips that walk, and the local walk, in tiles that no near source can reach: the conservative per-tile near radii of the tile and its eight neighbours are zero. The neighbours cover the aperture phase, which the tile radii ignore, up to 15 pixels of shift; beyond that every tile walks. It uses the fused potential only when front presence equals the cap; other radii use the regular exact potential traversal. Spatial and custom apertures descend uncertain cells rather than discarding them. The explicit gather layout uses seven storage buffers. The block gather output ends with one completion mark per 8x8 workgroup for the far occlusion pass and one for the gather, set after a workgroup barrier; the readback returns `GpuWorkIncomplete` when a mark is missing. Metal reports a command buffer that the system aborted (another process hanging the GPU, or a long submission after earlier long ones) to wgpu as completed, and the unwritten output would otherwise read back as black pixels. Preparation and streamed gathers do not carry marks yet. Gather uniforms occupy 64 bytes, lens uniforms 240 bytes, integral nodes 32 bytes, and their topology 16 bytes. For custom image apertures, a padded UV interval is rejected only when its closest point lies provably outside the normalized clip disk; with axial aberration this test runs per channel. Remaining cells descend to exact leaves. Do not ask for the range of the aperture over a node to accept it whole: that query cost up to 35 times the leaf reads it saved, for flat apertures too. Integral nodes are built directly in their packed GPU layout, avoiding a simultaneous raw-node copy. Nodes hold sums only. Where they lie (16-bit bounds, preorder subtree end, leaf children) is a topology that the near and far tree share and that depends on the frame size only; the block path keeps the buffer of the last size, so frame sides are limited to 65535.

## Settings and source context

Canonical CoC is positive near (in front of the focus plane) and negative far; `adaptive_coc_from_depth` negates the calculator output to produce it. Direct input passes through verbatim; depth and physical-camera conversion use `adaptive_coc_from_depth`. The Nuke fixture stays on 1/Z, including focal zero and negative depth. 2D mode uses a constant radius and requires no depth. Field curvature and focus tilt (`focus_shape.rs`) are added to the CoC of both in one pass in `coc_from_depth`, so the gather does not know of them. In 2D mode the radius then varies and can exceed the size: use `largest_radius` for limits and padding, not the size of the defocus.

The same pipeline handles Simple, generated and Image apertures, lens controls, physical camera settings, focal-plane visualization, generated filter preview, and padded ROI/stripe rendering. Preview requires BokehCreator mode. Source dimensions and GPU binding limits are checked before allocation. GPU allocation limits use the enabled adapter's actual limits, subject to the renderer's per-buffer maximum; streamed Accurate planning caps each preparation or accumulator buffer at 512 MiB. This cap is not an estimate of total adapter memory. Preparation needs 52 bytes per source pixel.

The highlight boost (`worker/adaptive_render/highlight_boost.rs`) scales the source once, after the CoC is known and before Fast halves the frame, so the gathers of both qualities and the highlight scatter read the same values. It adds light on purpose: an energy check compares with the boosted source. Its fade uses the CoC in full-size pixels, so a proxy gets the same gain. It gives way (`adapt`) by the part of a pixel's own blur that highlights fill, read from a summed-area table (`coverage.rs`): the gain makes up for the light that the blur spreads, which an area larger than the blur does not lose. A highlight at the edge of the source context depends on what lies one more radius beyond, so `highlight_boost_padding` adds the largest radius while it adapts.

ROI callers must request `renderer.padding(settings)` of pristine source context and retain full-frame coordinates. It is twice the radius, for the gather and for the background continued behind what it reads, plus a fixed reach (`ACCURATE_CONTEXT`, `UNIFIED_CONTEXT`). A preparation step that reads further has to raise it: with 16 px in Unified, tiles in Depth mode differed from the full frame by up to 3e-2 at a radius of 60 after the edge and continuation steps were added. When a host delivers less Source, the edge of what it delivers is treated as the edge of the frame, with the lens centre unchanged; it is never padded with transparent black, which would darken the pixels beside it. Astigmatism widens the context of a block by how far its warp lets a source reach (`astigmatic_halo` in `worker/adaptive_render/plan.rs`), bounded by the sources around the requested region; only a warp strong enough to fold distant sources into a disc needs the whole frame. `renderer.padding` cannot know the region and still asks for the whole frame. When an astigmatic Accurate request exceeds the ordinary block plan, exact Accurate streaming partitions the source into disjoint, globally aligned cores. Each core is prepared with a halo covering the jump-flood dependency chain, initialization neighborhood, and silhouette cleanup; halo pixels are context only and never contribute twice. Optical distances continue to use full-frame coordinates. Near radiance, validity, and maximum contributing radius are accumulated before potential occupancy, local coverage, and far terms; normalization and premultiplied composition happen once after all source cores contribute. One-pixel cores retain their implicit leaf root. Astigmatic Fast requests that exceed their existing adapter limits remain unsupported and return an error; other requests that cannot fit an available plan also return an error.

Convolution gathers only the nonempty absolute `process_region`; low-level outputs outside that region are zero, and an empty region requests the full frame. The ordinary block path retains its prepared source context. The streamed astigmatic Accurate path prepares source chunks, then releases normalized depth and redundant full-frame source/CoC copies before gathering. Its output accumulator stores 74 floats (296 bytes) per output pixel. A separate two-storage-buffer compaction entry point copies the four finalized RGBA floats into a 16-byte-per-pixel output buffer before readback; it performs no color arithmetic and does not enlarge the eight-storage-buffer gather layout. The compact staging buffer replaces the old 288-byte-per-pixel staging buffer. The gather covers the requested region plus the seven-pixel context needed for focus reconstruction. It retains selected immutable source textures, prepared base layers and packed tree buffers within a 1 GiB per-frame cache; resources outside that budget are uploaded and released per destination as needed. Host-side prepared and source chunks still scale with total frame area, with additional copies where chunk halos overlap, so this bounds cached GPU resources and individual working allocations rather than total host or process memory.

Focus reconstruction reads prepared pixels from the owning source cores across chunk seams. For ROI output, the stream gathers the seven-pixel reconstruction context and copies only the requested region back to the caller. HDR values, premultiplied fractional alpha, and Nuke 1/Z conversion retain their existing semantics.

## Post pass: lateral chromatic aberration, diffusion, bloom and vignetting

Water drops (`post.water_drops`, `adaptive_water.wgsl`, `post/water.rs`) run first of all post effects. With glass at focus, the light of a pixel passes one point of the glass, so the bend `g` there moves the whole cone of rays, and the result is the image read at `x + g(x)`. A real drop shows more than the whole frame, at a few percent of its size, so the blur of the scene shrinks with it and is gone. Drops here can only look within the frame, less far, so they read the source before the blur: reading the blurred image put a smooth smear in every drop, which looked like glass and not like water. The shader places the drops itself, at most one per cell of a grid that is fixed to the frame, in five sizes; each is a cap of a sphere that bends light with the refractive index of water, and where drops touch their slopes blend by height. Every drop is a function of the frame number times the speed, never of the frame before, so a farm renders frames in any order: drops in the cells live, shrink and return elsewhere in their cell, and running drops go down winding columns with two waves on their speed that never bring them to a stand or back. A drop in a cell shrinks to nothing where a running drop just passed. Past a slope of 0.75 water reflects all light back, so the rim fades to a faint view of the other side: by the dark edge setting where that is darker, and always where it is brighter, so that the setting only takes light away. A map (`post/water/map.rs`) either scales the chance of every drop by its value at the middle of the drop, so that no drop is cut, or replaces the drops by a height. The slopes of that height are taken from the full-precision image and uploaded with it, because differences of half floats would show as steps. Each of the 16 samples of a pixel bends by another wavelength, because three channels with one offset each showed three separate lights. It reads a mip chain of the image, whose size and origin are multiples of its coarsest texel (64 pixels), so that a ROI has the levels of the whole frame, and returns a layer: what the drops show times their cover, with the cover as alpha. Glass out of focus blurs that layer with the ordinary 2D render and puts it over the image. The glass lies in front of the focus and a 2D render keeps the bokeh upright, so that render gets the bokeh turned by half a turn (`turns_bokeh`). The radius of that blur is the circle of confusion of a point at the distance of the glass, set by hand, or, in 2D mode, which has no focal plane, a 48th of the frame width less the size of the defocus: the more the scene is blurred, the nearer the focus is to the glass. This is exact for a sharp scene up to the parallax inside a drop; where scene and glass are both blurred, the two blurs are treated as independent, which softens the drops inside a disc. Drops look at most 1.45 times the refraction away, and farther by twice the dispersion, which widens the rendered region and `padding()` along with the padding of the second render. Pixels without a drop keep their bits, and alpha never changes.

The wet lens (`post.wet_lens`, `adaptive_wet_lens.wgsl`, `post/wet_lens.rs`) runs next. Water on the front glass is far out of focus, so it shows only as the light that it spreads. The source, before the blur, is gathered on the CPU into at most 256 lights above the threshold, in squares of 16 pixels that double until they fit. Every light then sends grains through random blobs of water, and the shader counts where they land, in atomics at half resolution: only this forward pass gives the folds of real caustics, which no blur or drawn shape does. A light at `L` shines on the whole glass. The water at `g` bends its light to `s = L + b(g)`, which is seen only if it enters the aperture, at `p = g - V s` with `|p| <= 1`; `V` is the variation. This one test gives both motions of real footage: a flare travels with its light, but shows only within `1 / V` around `g / V`, where its drop is. With a small `V` that is the whole frame and it keeps its shape, and with a large `V` it lights up, changes and goes out while the light passes. Drawing `p` instead, with `g = p + V L`, made every flare follow its light. The glass between the drops is clear; when water covered it, every lamp had a cloud and the picture looked like a nebula. Grains follow a Weyl sequence with integer steps, as `f32` steps repeat after some thousand grains, moved by a random share of their distance, since the bare sequence showed as dotted edges. Every grain has a wavelength of its own; three fixed ones gave three separate edges. Smooth parts of a veil hold few grains per texel, so the counts take a mean over 9 texels where it differs from that over 5 by no more than the noise. Planes are drawn analytically, fixed to the frame, and only their brightness follows the lights; soft drops read the mip chain of the water drops. As any light of the frame can flare anywhere, `padding()` is the whole frame and `stripe_height()` is one stripe. Alpha never changes.

Lateral chromatic aberration runs first in the same submission: the `aberrate` entry point of `adaptive_post.wgsl` resamples red and blue radially about `render.center` (a zero centre means the frame centre), each by a shift `amount * D/2 * h^gamma` of opposite sign, `h` being the distance over half the diagonal `D`, measured in pixel-aspect-corrected distances like the other lens effects. It samples Catmull-Rom limited to the min/max of the nearest 2x2 texels, so HDR highlights neither ring nor go negative; green and alpha are copied. The sample offset is computed from the pixel's full-frame offset alone and applied to the local texel, so a ROI window rounds exactly like the whole frame (computing the position in global coordinates differed by 1e-5 of the peak). Its reach, the largest shift in the frame plus 2 texels for the cubic, widens the rendered region and `padding()`; texels beyond the widened window clamp to its edge.

Diffusion and bloom (`post` settings, `adaptive_post.wgsl`, `worker/adaptive_render/post.rs`) scatter a share of the light of the rendered frame into a wide halo. They run after the gather, never inside it, because the halo of a lens does not depend on focus and so acts on the defocused image, and because the pass then needs no CoC, layers or aperture. The pass is `out = I - s*E + s*(E conv G)`, with `E` the whole image for diffusion and the soft-thresholded highlights for bloom. `G` sums Gaussian-like pyramid levels of equal weight per octave (the last level's weight fades in with the size, so the radius is continuous). Every level is built with the [1 3 3 1] downsample and a (1 2 1) tent upsample, whose weights add up to 1, so `G` is normalised and the pass moves light without adding any. Texels outside the working region drop out of each average, which keeps constant frames constant; light that would scatter beyond the frame edge is not conserved. Only RGB scatters; alpha is untouched, and nothing is clamped. Diffusion runs before bloom.

Vignetting (`post/vignetting.rs`) comes last, since the light that diffusion and bloom scatter passes the same lens. It multiplies the finished colours on the CPU: the frame is in host memory by then, and another trip to the GPU takes longer than the gain. It never depends on the blur, so it does not reopen how catseye normalises evenly lit areas.

The size is a share of `settings.render.resolution.x`, so proxies and ROIs match. The kernel is negligible beyond four texels of the coarsest level (`SUPPORT_TEXELS`, below 1e-4 of the peak, checked by `hardware_halo_is_normalised_and_negligible_beyond_its_reach`). `render_with_block_limit` renders the requested region widened by the reach of each pass, clamped to the full region and aligned down to the coarsest texel on the global grid; without that alignment the pyramid levels of a ROI sit on another grid than the full frame's and the result differs by about 1e-3. The scattered window is cropped back, so the context the caller supplied around the requested region is never overwritten, and `renderer.padding` grows by the same margin. The widened render is a normal render of a larger region, so both Accurate and Fast take the pass. Disabled passes are skipped before any copy or GPU work. The focal-plane overlay and the bokeh preview never scatter.

## Non-obvious invariants and failure modes

- macOS aborts GPU submissions that run too long, or when another process hangs
  the GPU, and wgpu reports them as completed. So every compute pass is recorded
  through `PassRecorder`, whose last dispatch in each pass raises a count, and
  `wait_for_gpu` returns `GpuWorkIncomplete` when a pass is missing. Never submit
  render work past it. The block gather also marks each workgroup. An exact gather
  runs in bands of rows, each sized to about 0.1 s from the time of the one
  before; short gathers stay one submission, since every wait between bands costs
  up to 2 ms. A band of few pixels may take 0.25 s: it leaves much of the GPU idle
  and takes as long as its slowest pixels, so making it shorter only adds bands.
- `wait_for_gpu` also returns `AdaptiveCancelled` once `abort::set_aborted` was
  called, so a cancelled render stops after the submission that runs. The flag is
  one for the process; the plugin can use it because its instances take turns
  (`opendefocus-ofx/src/render/turn.rs`). It asks the host on the thread the host
  called and renders on another.
- `OpenDefocusRenderer::with_short_stops` is for renders that a host may drop at any
  moment. The GPU finishes what was submitted, so these submit less at a time and
  wait for each part; the pictures are the same. The viewer uses it for the steps
  that a change stops: at 4K the longest parts took 90 to 740 ms, and now most take
  under 30 ms, while Accurate as a whole takes up to 45% longer. Its gather bands
  are sized by the pixels that they gather. The half-size and the exact render of Unified take turns
  per band (`take_band_turn`), as two bands at once took up to ten times as long as
  each alone; a render takes its `Turn` before the turn of its band, or both wait
  for each other. A render that got its turn first looks whether it has to stop: the
  other one often hands it over because it stops too. What is left are single pixels
  at depth edges that read 80 ms of the trees: no smaller band makes those shorter.
- Generated filter preview requires both `filter.preview` and `BokehCreator`
  mode. A stale flag in Image mode still requires the custom aperture. Generated
  bokeh aspect zero is valid; Image mode ignores that aspect setting. Preview
  uniforms are 96 bytes; row chunks retain global coordinates and cap each
  output buffer at 64 MiB. Bokeh preview does not upload unused source/depth.
  Skip `atan2` at the exact lens center: Metal can return NaN for `(0, 0)`;
  the center angle is the configured angle, matching the aperture generator.
- Onion rings live in the generated aperture. The generator fades them between four
  and two texels per ring, and the aperture mips average them in small discs. 2D
  mode reads a single level otherwise; with rings it builds the mips too, because
  a disc of a few pixels turned the rings into moire. They cost Accurate up to a
  third of a frame, as fewer nodes are flat enough to weigh whole.
- A non-square image aperture (generated bokeh with an aspect ratio, or a
  custom image) of width over height `a` spans the ellipse with semi-axes
  `min(a, 1) r` and `min(1 / a, 1) r` inside the disc of the CoC `r`
  (`aperture_extent`), so search radii, tile radii and padding stay
  conservative. Fast squeezes its sample pattern into that ellipse; without that,
  many samples of a narrow aperture land outside it. Simple mode has no aspect.
- The CoC is scaled by the pixel aspect `p` on the host, and the gather squeezes
  the bokeh back along the wide pixel axis (`pixel_aspect_scale`: x by `p` when
  `p > 1`, y by `1 / p` when `p < 1`), so it looks round on a display with that
  pixel aspect. The squeeze combines with the aperture ellipse and stays inside
  the disc of the CoC. The plain-circle pipelines, disc-edge blocks and image
  grouping assume round support and run at a pixel aspect of one only; the Fast
  highlight scatter draws the squeezed ellipse.
- GPU normalized UV samples put texel centers at `(n + 0.5) / resolution`.
  Any host-side reference sampler must use `uv * resolution - 0.5` for linear
  sampling.
- Simple inverse-foreground phase uses the configured filter-box resolution,
  with a one-filter-texel displacement of `2 * radius / filter_resolution` per
  axis. The saved Legacy 8x8 Simple placeholder is not that resolution.
- Conservative aperture intervals are proofs of aggregation eligibility, not
  discard predicates: uncertain nodes descend to leaves. Include the half-pixel
  circular coverage fringe (2.5-pixel support for a 2-pixel disk). Lens cells can
  aggregate only when spatial opacity and aperture weights are constant. Reuse
  equal-scale bounds queries only for equal signed axial scales.
- The astigmatic bound of a node widens its shifted box back to the unshifted
  one only where the leaf could drop the offset: where the destination's pixel
  position lies in the node's screen box. Widening every node that way made
  astigmatic frames a third slower. A bound that keeps the offset's correlation
  with the position, one coefficient interval per axis, was tighter but slower.
- Gamma of the catseye and the astigmatism raises the distance from the lens centre to a power and keeps the direction
  (`radial_pow`). Raised per axis, as Legacy did, the effect points away from the centre. `NON_UNIFORM_POWERS` compiles the
  powers out where nothing uses them: read from the uniform they cost 16% of an Accurate frame with a catseye.
- The local walk gathers a disc of at most 2 px. Catseye and barndoors only clip
  a simple disc, so its distance test bounds their support too, and the leaves
  weigh what the clip removes at zero. Classifying every node through the lens
  bounds instead cost 4% to 10% of a frame. Astigmatism and axial aberration
  move sources and keep the classification.
- Axial aberration above amount 8 can reverse and enlarge RGB CoC beyond the
  base radius. Padding includes `max(1, abs(1 - abs(amount) / 4))`; preserve native
  per-channel signs and phase rather than enlarging a scalar radius alone.
- Disjoint source cores align to the global 16-pixel tile grid. Preparation
  halos include the sum of jump offsets, the 7 px around a seed that decide whether
  it is clean, and the cleanup reach.
  Crop prepared output to the owning core: overlapping contexts never contribute
  twice. Unsigned shader geometry is full-frame-local; signed lens origins and
  negative global tile origins must still be preserved.
- Stack/texture/buffer limits must be checked before allocation. Thin panoramas
  can fit a pixel budget while exceeding a texture axis. Preorder subtree ends
  are strictly forward and skip only contained descendants. Eight storage
  bindings are required; automatic layout inference can remove unused bindings,
  so convolution uses its explicit shared resource contract.
- Focus reconstruction must distinguish an isolated subpixel crossing from a
  real focused surface. Keep opaque focused silhouettes sharp. Rebuild a
  crossing only when the `CoC` reaches 0.75 px within half a pixel on both
  sides; a resolvable ramp (receding floor, curved silhouette) keeps its sharp
  row, and rebuilding it draws streaks. A near centre keeps its own source under
  the local layer until it enters the front regime (`CoC` 1 to 2); a far centre
  hands over to the far gather only above the 0.5 px gather inclusion radius;
  lower thresholds leak the occluded far continuation into the first near row
  and draw a line along the focal plane. In Fast's sampled gather that source
  fills only the local layer's geometric gap, and the local layer keeps only
  its share beside the front share of pixels in the 1 to 2 regime: `over`
  with layers normalized by their own weight counted a transparent near pixel
  there up to twice. Opaque content composites as before. Fractional alpha
  is premultiplied coverage, not geometric validity. Restore opaque coverage only
  after proving the original source alpha plane is opaque (`alpha >= 1 - 1e-6`
  everywhere). A single opaque point on transparent black must blur its alpha.
  Streaming computes the proof once across every disjoint source core, including
  remote cores, and passes it through cached and uncached submissions. Test-only
  render references apply the same coverage policy before focus reconstruction.
  Keep independent transparent-point energy gates alongside those references.
- The front layer is normalized by the potential disc area at its silhouette
  (its coverage) and by its own gathered validity inside the surface, where
  front pixels whose `CoC` is below the potential radius bias that coverage by
  several percent. The hand-over ramps over potential occupancy 0.9 to 1, the
  outer quarter of the potential radius; a 0.99 to 1 ramp switched between the
  two normalizers within about a pixel and drew a ring inside the blurred red
  sphere at focal 5.44 and hard edges along the near floor at 18.70.
  Where every near pixel that the potential disc weighs is fully occupied, the
  occupancy is one whatever the lens weights, so the block gather skips the
  potential walk. A walk without lens weights proves it: occupied nodes and
  nodes outside the disc end their subtree, any other node it would weigh ends
  the proof. Inside foreground surfaces that removes most of the potential walk
  (catseye with astigmatism 18% faster, the generated bokeh image 24%, axial
  aberration 14%).
- The far layer is one normalized gather, so far surfaces need their own
  occlusion: otherwise a strongly blurred far background bleeds through a less
  blurred far surface in front of it, and the hand-over from the sharp source to
  the far gather draws a line where that surface's `CoC` passes 0.5 to 1 px.
  Each far destination probes the far layer on a disc of twice its own far
  `CoC`, which tests every behind source's ray at the depth of that radius: the
  farther part of a receding plane or curved rim lies on the open side of the
  disc and keeps its reach. Pixels block fully up to 0.8 of the probe radius and
  not at all above it; sources are partly behind above the radius and wholly
  behind from 1.25 times it. Every weight must stay continuous in space and in
  `CoC`: a minimum over the probe disc (such as the nearest open `CoC`) jumps
  when one pixel enters it, and a hard `coc > behind` cut switches along an
  iso-`CoC` contour; either draws a hard arc inside a blurred far surface.
  Behind sources are hidden by a half-plane fitted to a one-sided open area
  (silhouettes) or, where the open area surrounds the destination, by the
  blocked fraction. A farther part of the same surface beyond the probe radius
  counts as open there, so at a step in depth the background showed through as a
  bright crack. Where such pixels fill part of the disc, a second probe, four
  times deeper, takes over the sources behind it, but only where it is clearly
  less open than the first: at the outline of the surface it reaches past it.
  Its hidden sum is a second walk, because one walk that carries both occluders
  cost up to 27 % of a frame, also without any second surface. The exact
  pre-pass leaves the hidden sum (premultiplied RGBA and the alpha validity) in
  the pixel's five output slots; apertures whose channels weigh differently
  (custom images, lens effects, axial aberration) get three more floats per
  pixel after that layout for the red, green and blue validity, so each channel
  subtracts its own hidden weights. The exact gather subtracts the sum. Fast
  weights its samples with a sampled probe disc; streaming accumulates the probe
  cover in result slots 68 to 71 (74 to 78 for the second probe) and the hidden
  alpha validity in slot 16. When nearly all of the far gather is hidden, the
  remainder is cancellation residue: exact and streamed gathers blend to the far
  surface's own colour by the visible fraction of the alpha totals
  (`far_visible_color`), never back to the uncorrected gather, which is the
  leak. Streaming must subtract per chunk without clamping and apply that rule
  once to the sums. The probe cover and the hidden sum share one stackless
  far-tree walk (`far_walk`).
- The bright discs of Unified follow the ray to their light instead: it crosses the
  depth of `CoC` `c` at `c` over the `CoC` of the light of its way, and a surface
  blocks it where its own `CoC` is `c`. The host lists per tile up to 32 depths at
  which a surface is near enough to matter (`discs/depths.rs`), none over plain
  background, and per cell of 16 px the depths that it shows, so most rays pass a
  depth with one read. The discs of one lamp share a ray. Together that keeps the
  search within 1 to 2 ms; without the cells it took up to 10. Testing only the
  depth of the pixel's own surface stamped the sharp outline of blurred reeds into
  the lights behind them.
- Eclipsed bokeh (off by default) hides the far sources whose ray a blurred near
  surface blocks. A source at offset d of `CoC` b reaches pixel p through the
  aperture point -d / b and crosses the depth of `CoC` f at p - d f / b. The near
  surface there is read from the near map: half-float texels with the front
  occupancy (validity, front ramp and alpha), `CoC` times occupancy and the `CoC`
  range, with seven mips, 10.7 bytes per pixel of the frame, built on the host
  from the prepared layers. Block, Fast and streamed gathers share it; streamed
  chunks read one full-frame map. f is found with three fixed-point steps from
  the largest, the smallest and, for wide ranges, the middle `CoC` that reaches
  the pixel (`near_reaching_range`). The map range bounds whole nodes of the far
  tree. Where it does not, one ray stands for a node that covers one pixel of
  the map, or two when the node has one colour, with the mip that filters that
  size. Larger footprints move the cut in steps of the node: two and eight
  pixels drew stripes of about 3 px in cut bokeh, and still larger ones soften
  the silhouette in single highlights. Eclipsed
  sources join the far occlusion's hidden sum, so the remaining far gather is
  normalised by the visible rays and the front coverage alone dims it. `ECLIPSED`
  is a pipeline constant: disabled renders are bit-identical. The visible
  sources near a silhouette lie behind it, where the far layer is a continuation
  of about one maximum radius; where fewer are found than the front coverage
  leaves open, in any channel, the eclipse fades to the gather without it
  (`eclipsed_far_color`), because the few that are left show as streaks or
  coloured wedges, and any other colour as an arc along the silhouette. Where
  nearly every source is hidden, the visible colour also falls back to that
  gather and not to the far surface at the pixel, which behind a silhouette is
  the continuation and copies highlights beside it as sharp specks. That
  gather still has the far surface's own occlusion, so the hidden validity of
  the far surface alone is kept beside the hidden sums. Scattered Fast highlights take the same
  `near_eclipse`, and foreground pixels no longer hide them whole. The map and the test use one radius for all axial channels, and rays
  outside the aperture (astigmatism) are shortened to it, so lookups stay within
  one near radius and the existing padding.
- Layers (`render_layers`, `worker/adaptive_render/layers.rs`) render from front
  to back, each as a picture of its own, and are composited with "over". The
  order alone decides what is in front; depth decides only the blur. A layer
  behind others tests each of its rays against them with `near_eclipse`, on one
  near map per layer in front (an array texture of 7), whose CoC keeps its sign
  because a layer in front may itself lie behind focus. The layer is normalised
  by the rays that remain (`LAYERED`), and the "over" dims it by the coverage in
  front: the same product, so white over white stays white. The fade of
  eclipsed bokeh to the gather without it does not apply, because what lies
  behind is real. A disc drawn on its own (`draw_discs`) has no gather to
  normalise it, so it divides by the open share instead, and it may not skip the
  layers that cover a whole reach, as a gather may: that left the disc bright
  behind a sharp surface. A surface at a CoC of exactly zero is moved to 0.01,
  since the test divides by it. Sources in front of focus are cut too, with their
  rays running the other way. The front gather is a coverage, so what the test
  hides is subtracted from it and its normaliser shrinks to the open part of the
  aperture (`cut_front`): read off the sources themselves where they fill the
  aperture, else from 256 rays. A disc reads the maps at the level that fits the
  width of the light it stands for; at the finest level the discs of a wide light
  each had a sharp cut, seen as a comb of lines. The effects of
  the whole picture run once, on the composite. A single layer takes the plain
  path and `LAYERED` is a pipeline constant, so other renders are bit-identical.
- No setting, host, or saved state may select a CPU render path; there is none.
  Reproduce the bundled
  depth case with 1/Z, including negative depth and the x=1379 zero column.

## Spherical aberration

- Model (`spherical.rs`, mirrored in `adaptive_convolution.wgsl`): `k = SPHERICAL_K_MAX * amount * sign(coc)`
  with canonical CoC positive near, so a positive amount gives far discs a bright rim and near discs a bright core. With
  `u = |d| / R` the pupil radius `rho` solves `rho + 2k rho^3 = u (1 + 2k)` (one Halley step from a fitted start; the profile is within 0.07 % of the exact one), and the weight is
  `(1 + 2k)^2 / ((1 + 2k rho^2)(1 + 6k rho^2))`, whose mean over the unit disc is exactly 1, so a plain disc keeps its energy.
  Image apertures do not: the profile multiplies their own brightness, so their energy changes by the profile's mean under it.
- The profile peaks at the rim (up to 7 at k = -0.15), which a disc of a few pixels samples badly. `k` fades in between
  `SPHERICAL_FADE_FROM` and `SPHERICAL_FADE_TO` pixels of full-size radius (`full_size_scale` is the inverse of the proxy scale,
  so Fast, which renders at half size, and proxies agree with Accurate). A pixel that reaches past the rim weighs the profile
  at the middle of its part inside (`pixel_share`); at its centre the weight jumped by the rim peak.
- Every place that forms a weight applies it: leaves, quads, integral-tree node acceptance, the sampled Fast and Unified
  gathers and the highlight discs. It is a lens feature switch (`NON_UNIFORM_BITS`), so it routes away from the plain
  circle pipelines and a disabled effect renders byte-identical to a build without it.
- Edge blocks weigh at block centres, so they stay on only where the profile changes by less than `SPHERICAL_EDGE_SLOPE` over a
  block, and have a weight per channel with axial aberration, whose channels have different profiles (`splits_edges`).
- A tree node holds sums, so accepting one weighs its pixels by the mean profile. Cauchy-Schwarz bounds the error by the
  deviation of its colour times half the profile's change over the node, and the node must also have a second-order term below
  `SPHERICAL_CURVATURE_LIMIT`. Both need the nodes' deviations, which the host builds whenever the effect is on and a disc is large
  enough to show it (`weighs_nodes_by_deviation`); without them the node spread is 1 and few nodes are accepted. Tolerance
  `SPHERICAL_NODE_TOLERANCE = 0.001` with curvature limit 0.01 was chosen from a sweep against all-descend (every node descended
  to its pixels), on an M1 Max at 1080p:

  | tolerance / curvature | lights, 0.75: mean / max error, ms | render3d, 1.0: mean / max error, ms |
  | --- | --- | --- |
  | 0.002 / 0.02 | 0.048 % / 1.2 %, 605 | 0.019 % / 1.8 %, 1280 |
  | **0.001 / 0.01** | 0.028 % / 0.53 %, 562 | 0.009 % / 0.83 %, 1400 |
  | 0.0005 / 0.005 | 0.014 % / 0.24 %, 621 | 0.005 % / 0.28 %, 1505 |
  | all descend | reference, about 2.5x slower | reference, 4083 |

  CLI at 1080p on the render3d scene (amount 0.75, seven repeats, median): Accurate 375 ms on main, 393 ms with the effect off
  and 1569 ms on (4x); Fast ("unified") 169, 171 and 230 ms (1.35x). The Accurate cost is the weight per pixel and the nodes
  that must descend near the rim.

## Coma

- Model (`coma.rs`, mirrored in `adaptive_convolution.wgsl`): the ray through the pupil position `b` lands at
  `b - 2 (c . b) b - (|b|^2 - 1) c`, as a share of the radius. `c` points from the lens centre to the source and is
  `COMA_MAX * amount` long in a corner. The last term moves the disc by its mean, so its light stays centred. The weight is the inverse
  of the Jacobian, which keeps the energy. The map is even in `b`, so the tail points the same way on both sides of the focus.
- The map folds at a strength of 1/6. `COMA_MAX` is 0.1, because the tip gets brighter by `1 / ((1 - 6k)(1 - 2k))` and pixels sample a
  steep tip badly: at 0.15 a disc of 16 pixels lost 3% of its light and moved by half a pixel. It fades in between `COMA_FADE_FROM`
  and `COMA_FADE_TO` pixels of full-size radius for the same reason.
- `c` depends on the source and never on the pixel that gathers, so every pixel of a disc sees the same disc. A disc reaches
  `1 + 2k` times its radius, which padding, tile reach and node bounds include.
- The rim lands at `1 - 2 c . d` in the direction `d`. Nodes are tested against that rim in the image instead of in the pupil, as the
  discs are convex and their rim is known there. Beyond the rim the inverse goes on in a straight line, so the soft edge never meets
  the fold.
- With axial aberration every channel has a disc of another size, and so another coma (`channel_warp`). Those renders are the slowest.

## Lens dirt

- Model (`dirt_transmission` in `adaptive_convolution.wgsl`): a ray from a source at `s` to the pixel `x` passes the pupil
  at `a = (s - x) / coc`, with the signed CoC, which turns the image by half a turn in front of focus. The dirt sits in front of
  the pupil, so the ray crosses it at `size * a + shift * h`, with `h` the place of `s` in the frame. Half the shorter side of the
  image is one unit. A 2D frame lies on no side of the focus and keeps the image upright.
- Dirt takes light away, so it weighs the sums of the colours and never the weights they are divided by: those would divide it out
  again. Coverage stays as well, or a dirty foreground would let the background through. It fades in with the radius as shimmer does.
- With axial aberration each colour reads the glass at its own radius. Astigmatism and coma bend the ray before it is read.
- `lens_dirt.rs` builds the mips on the CPU, because every texel also holds the standard deviation of what it covers in its alpha.
  A gather over clean glass then costs nothing extra: nodes are accepted there as without dirt. Images over 2048 texels are
  reduced, and the texture is kept while the image stays the same.
- A node is opened where `(spread + DIRT_EVEN_SPREAD) * deviation` exceeds `DIRT_NODE_TOLERANCE`. The second part is needed because
  the filtered image reaches past the borders of a node, which errs also where the colour is even. Accurate on a ramp of 60
  pixels of radius with 120 lights and a dusty image, against opening every node (1318 ms), 1080p on an M1 Max; off takes 166 ms:

  | even spread, tolerance | p99 / p99.99 / largest error | ms |
  | --- | --- | --- |
  | 0, 0.003 | 0.39 % / 2.63 % / 13.2 % | 277 |
  | 0.05, 0.003 | 0.37 % / 0.81 % / 2.0 % | 408 |
  | **0.1, 0.003** | 0.19 % / 0.39 % / 1.0 % | 451 |
  | 0.2, 0.003 | 0.08 % / 0.19 % / 0.5 % | 487 |
  | 0.2, 0.01 | 0.38 % / 0.72 % / 1.6 % | 406 |

## Shimmer

- Model (`shimmer_weight` in `adaptive_convolution.wgsl`): a source at `s` that reaches the pixel `x`
  weighs `1 + amount * (n(p) - 1)`, with the pattern `n` read at `p = s + m (x - s)` in full-frame pixels. At `m = 1` the
  pattern would stand still on the screen; at `SHIMMER_MAGNIFICATION = 2` it follows a light at half its speed. It fades in
  with the radius as spherical aberration does.
- The pattern (`shimmer/glass.rs`) is the density of light behind uneven glass: rays bent by the slope of smooth noise
  gather in bands and lines, and as none is lost the mean is one. It is a repeating tile of 1024 texels, built once per
  process on first use and uploaded as `Rgb9e5Ufloat` with mips, which cost less than evaluating even four cells of noise per
  source. A seed moves the start in the tile, so it needs no new one.
- The tile has two looks, `SOFT` (a few broad bands of low contrast, as in footage of real lenses) and `SHARP` (thin
  lines), which the softness mixes linearly. Each has two tints, with the colours close together and far apart, which
  the rainbow mixes. All keep the means and take no weight below zero, so every mix does. They are mixed once per
  softness and rainbow (`Pattern::shared`): a texture with both looks made every frame 11 % to 18 % slower, as the
  gather then reads twice the data. The contrast of both drifts over distances wider than most discs (`PLACE_BLUR`), so
  that some discs are nearly clean.
- A tint (`shimmer/spectrum.rs`) is the brightness shifted by another distance for each of 15 wavelengths, times the
  colour of that wavelength. It changes no brightness, so two numbers hold it, and green follows from red and blue. A
  texel holds the weight of each channel; the shader takes the brightness and the tint out of it. Each channel is
  weighed and normalised by its own weights, as with axial aberration, so an even area stays neutral. Alpha takes the
  brightness only.
- Bands wider than a disc would change the disc's light as a whole, and the gather's normaliser would divide a part of that
  out, so the qualities would disagree. The tile therefore has five layers, for disc radii of 16 to 256 texels, each evened
  out by its own mean over the surroundings (`SURROUND = 0.35` radii); single discs keep their light within 1.3 % (standard
  deviation) and a grid of them within 0.3 %. Evening out in the shader instead lost 2 % of the light in Accurate: the mean
  of a quotient over a node is not the quotient of its means.
- Every lookup is filtered for the box that the destination and source pixels span in the pattern, so detail finer than a
  pixel averages out instead of flickering.
- A node is accepted with the pattern's mean over it where its colour deviation times the pattern's deviation inside it is
  below `SHIMMER_NODE_TOLERANCE`. That bound assumes an exact mean, but a mip is wider and rounder than a node, so nodes are
  also limited to `SHIMMER_NODE_SIDE` texels. Sweep against all-descend, amount and colour 1, Accurate, M1 Max at 1080p:

  | softness, node limit | render3d: mean / p99.9 error, ms | lights: mean / p99.9 error, ms |
  | --- | --- | --- |
  | 0.9, 8 texels | 0.021 % / 0.4 %, 883 | 0.017 % / 0.4 %, 819 |
  | **0.9, 16 texels** | 0.031 % / 0.8 %, 770 | 0.026 % / 0.4 %, 612 |
  | 0.9, 32 texels | 0.043 % / 1.5 %, 708 | 0.068 % / 0.5 %, 579 |
  | 0, 8 texels | 0.038 % / 0.6 %, 1177 | 0.076 % / 2.6 %, 832 |
  | **0, 16 texels** | 0.069 % / 1.0 %, 1074 | 0.201 % / 2.7 %, 620 |
  | 0, 32 texels | 0.125 % / 1.7 %, 1017 | 0.471 % / 4.1 %, 592 |

  The colours do not add to it: on the wizard scene the error at softness 0 is 0.077 % in the mean at colour 1 and 0.064 %
  at 0, and 2.1 % at p99.9 for both.
  At softness 0 single pixels are up to 15 % off, where a 2x2 node inside a light of a few pixels softens its finest lines.
  It does not flicker: with a light moving a pixel per frame the second difference between frames is 0.0059 against 0.0055
  with every node opened.

## Lessons from measured regressions

An opaque-foreground early return that was algebraically exact slowed an earlier
native Metal case by about 9.7% and was reverted. Fewer operations are not a GPU
speed measurement: control flow and register pressure require matched hardware
runs. Native circular scalar/fused specializations preserve exact integration;
do not turn them into sampled or softened shortcuts.

Folding the far occlusion into the exact gather cost 6% to 14% at 1080p on
Metal, about 6% of it with the occlusion code present but never executed. As a
separate pre-pass whose result the gather reads from its output slots it costs
about 0.2%. Keep work that only a few pixels need out of the exact gather
pipeline.

The far walk itself runs in that pass too, which leaves the far background in
the output slots: next to the front walks it cost up to a fifth of a frame more
(catseye, barndoors and astigmatism 1214 ms against 989 ms) than on its own.
Eclipsed gathers need the front's coverage for the far colour and keep it.

The exact gather shader serves every aperture and lens effect, and on Metal the
paths a render never takes still cost it: with the lens feature switches as
uniforms a 1080p radius-64 Accurate frame took 4.4 s with catseye, 12.1 s with
axial aberration and 57 s with a generated bokeh image; as pipeline constants
2.8 s, 6.0 s and 18 s, with the same output. Adding state to a branch that
catseye never executes slowed catseye by 20% before the specialization and not
at all after it. Specialize a pipeline rather than branching on a uniform for
whole features. Replacing the per-pixel traversal stacks of the general disk
and potential walks with per-channel subtree skip points measured 7% to 17%.
With axial aberration the front presence, and so the potential radius, differs a
little per channel. All channels share the largest one, so the potential disc is
walked once: with a walk per radius the generated bokeh with axial aberration at
a radius of 110 pixels took about 1900 ms instead of about 800 ms. The coverage
of the other channels is then that of a slightly larger disc: 0.04% on average
with the strongest aberration, up to 14% at single pixels on a silhouette, which
does not show beside the colour fringe there. Weighing small nodes of that walk
at one point saved another 20% but was off by about 1% for near layers with an
image aperture that has hard edges, and four points per node saved nothing.

For the sampled (Fast) gather the specialization takes 20% to 25% off a 1080p
frame with any lens effect or aperture image and 4% off a plain disc, now that
its frames are mostly GPU work; for a streamed astigmatic frame it gained 10%,
and sharing the stackless walks with the streamed gather another 6%.

In the plain-disc walks, reading a pixel's colour only once its weight is known
to be positive gained 4% to 5%, and reading and weighing 2x2 boundary blocks at
once with texture gathers another 4% to 9%. The sums round differently (2e-5 at
radius 200) and lie closer to a float64 reference.

In the plain-disc walks, not loading leaf pixels that provably weigh nothing
cost 8%, and replacing the leaf branches by selects cost 5%: on Metal the
branches, not the texture loads, are what a divergent walk pays for. Skipping
whole walks per tile, where every pixel of a workgroup agrees, is what gains.

Accurate may be slightly off where that saves time and cannot be seen: up to about
0.4% of a pixel's value, floored at 0.01, through image apertures (`image_tree`),
and typically 0.5% at disc edges (below). Judge such changes by looking at the
render, its amplified error and a focus pull, not by one threshold. The error of
weighing a whole node with its mean aperture weight is at most the deviation of
its summed colour times the deviation of the weights, so a node is aggregated
when that product is below `GROUP_TOLERANCE` of the pixel. Aggregating by the
aperture's range instead (earlier prototype: range within 0.1) changed 21% of the
pixels by more than 0.1%. Colour deviations follow the nodes in the node buffers
as records of eight, so the number of nodes is `topology[0].z`, not the buffer
length. The aperture texture has a layer of mean weights and one of deviations
for every group size. What decided the error:

- The mean weight, not the tolerance. Means of decimated Catrom mips were wrong
  at hard aperture edges by up to 1.2% of a pixel, whatever the tolerance. 2x2
  groups sample their four pixels, and layers are averaged without decimation.
- Larger groups need a limit on the deviation of the weights (6% of the mean),
  as their mean is interpolated, and a limit on how far the CoC range of the node
  moves it through the aperture.
- The radius of a node is its weighted mean, not the middle of its CoC range.

The pixels of an 8x8 tile take the same path through the tree, decided for the
whole tile. That alone is bit-identical and a third faster on Metal. Doing it for
catseye and axial aberration with subgroup operations gained nothing. Axial
aberration only scales each channel's aperture, so it walks the grouped tree once
per distinct channel scale; the node weights hold one over the squared CoC, which
the channel's squared scale divides. A channel scale at or below zero turns the
aperture over and takes the general walk. Apertures that are not square, larger
than 512 pixels, without mips (2D mode) or combined with another lens effect, and
streamed gathers, read every pixel that their exact walk reads.

Disc gathers of radius 32 and more weigh small square nodes across a disc edge as
four blocks (`is_edge_disk`), when the node is valid and of nearly one CoC and
colour; the potential disc does so for nodes that are fully or not at all
occupied. Reading the pixels at the edge was nearly all of the time of a large
disc, and axial aberration has three edges. What to keep:

- The radius limits are per node, not per frame, so the same pixels take blocks in
  every stripe and region. Trees carry deviations only when a tile reaches the
  radius; smaller discs gain less than building them costs.
- At least eight sides in the radius. With four, the blocks show as a grid in the
  error. The smallest axial channel counts too: at amount 4 its disc is tiny and
  blocks as large as the other channels allow were off by more than 100%.
- Barndoors count the pixels of each block they leave open. Their cut is
  separable, so one estimate per node, from the slope of the cut, gives the open
  columns and rows of all four blocks. It is checked at the pixels on either side
  of the crossing: along a straight cut every node errs alike, so a ramp or an
  unchecked estimate shows as lines (8%, and far more for extreme settings).
  Checking both ends of the node or bisecting cost a seventh of the frame for
  nothing visible.
- With barndoors, nodes span at most 0.05 px of CoC instead of 0.25. The count
  takes the mean CoC, and at 0.25 the cut moved across rows of nodes at once:
  lines of up to 5% error in a focus pull.
- Where the barndoors close the middle of a disc, what is left is a sliver along
  its rim, where blocks weigh the few open pixels poorly (18% at amount 2). Those
  discs read every pixel. So do blocks that astigmatism stretches.
- Colour deviation includes alpha, scaled to the colour. Highlights and noise
  stronger than a tenth of the node stay exact.
- Image apertures weigh such nodes too (`is_image_edge`), with the node's colour
  and CoC and the aperture sampled in at most 4x4 squares of one read each: single
  pixels up to a node of 4x4, group layers above that. The gain is in not reading
  the pixels: reading each pixel's CoC to make the weights exact cost most of it.
  The group layers must be clipped to the disc as the samples are
  (`build_aperture_groups`): unclipped they were off by up to 12% along the rim.
  A mean of four quarters is another 20% faster but off by up to 5% at hard edges,
  and squares of a magnified aperture by 1%, so there every pixel is sampled.

Streamed gathers read every pixel. Regions that start elsewhere have another grid
of nodes, so they differ from each other by as much as from the exact render.

Every disc gather, lens effects included, reads and weighs 2x2 leaf blocks at
once, except streamed ones. Lens frames spent their time in reading pixels one by
one and, with axial aberration, in classifying nodes channel by channel, not in
the lens maths: removing catseye's leaf maths altogether saved 0.3% of a frame,
so precomputing it per source pixel is not worth a texture. Blocks and testing
all axial channels at once measured 2.2x on catseye and 2.5x on axial aberration.
Fusing the near and potential walks, which helps the plain disc, gained nothing
there.

Full-frame host loops (CoC conversion, readbacks, scans) run in bands
through `src/parallel.rs`, which falls back to the calling thread on the web;
that took 47 ms off every 1080p Accurate frame. Use it instead of spawning
threads directly.

The block gather builds its trees on the GPU (`adaptive_integral_tree.wgsl`),
one pass per block size, from the layer buffer that the layer textures are
packed from. Building them on eight host threads and uploading them took 40 ms
of a 1080p frame; the passes take about 1 ms. Streamed gathers still build them
on the host. Keep frame-sized data on the GPU between stages: one upload or
readback of a 1080p layer buffer costs about 5 ms. The source texture is
therefore written there too (`pack_source`), from the source and the prepared
layers that the preparation leaves on the GPU: correcting it on the host and
uploading it again took 7 ms. The texture passes write storage textures;
filling buffers and copying those into the textures took 6 ms more. The trees
are submitted before the host scans the layers, which need not wait for them.
Copying uploads on several threads, submitting the trees before the layer
readback, and starting each tile's walks at the smallest tree node around its
sources (1 % of the gather) gained nothing overall.

Uploads and readbacks go through `runners/wgpu/transfer.rs`, which keeps their
host-visible buffers of 1 MiB and more for the next frame, at most 256 MiB per
direction. Creating such a buffer took longer than the copy: 40 MB took 7.6 ms
to upload and 4.9 ms to read back through new buffers, and 3.5 ms and 1.8 ms
through kept ones.

The large buffers that only the GPU uses (sources, seeds, prepared layers, trees,
gather output) come from `runners/wgpu/working.rs` and return to it when dropped,
at most 512 MiB together: a 1080p frame needs about 400 MB, larger frames reuse a
part. That took 12 ms off a 1080p Accurate frame and 4 ms off a Unified one. Three
rules keep an earlier render out of the next. A reused buffer is cleared on the
GPU, because skipped quadrants, padding and one-pixel trees rely on zeros; that
costs nothing measurable. It is bound to the size that was asked for, never whole:
shaders use `arrayLength`. And the recorder holds it until its work is submitted,
because another render could take a buffer dropped before that and have it
overwritten.

All plugin instances in a process use one renderer
(`opendefocus-ofx/src/render/instance.rs`), so the device, the pipelines and the
kept buffers exist once, and limits on kept memory hold for the whole comp: four
1080p Accurate nodes peak at 1.1 GB instead of 2.7 GB. `OpenDefocusRenderer::share`
gives each instance its own pass checks and its own cached aperture, shimmer
pattern and topology, because nodes with other settings would replace each
other's on every frame. The instances take turns, one render each: four 1080p
Unified nodes at once peaked at 3.1 GB instead of 1.4 GB for 10% less time, and
four Accurate nodes at once took longer than one after the other. Users of the
library may render at the same time on shared renderers; each waits for its own
submissions only, not for the latest on the device. A lost device is replaced at
the next render.

The host does not read the prepared layers of a block back either.
`adaptive_summary.wgsl` reduces them to the reach of every 16 px tile, the capped
pixels and the narrow focus crossings, which `LayerSummary` holds; that took 7 ms
off a 1080p Accurate frame. `LayerSummary::of` computes the same on the host for
layers that a caller provides, and a hardware test compares the two: change the
shader and `summary.rs`/`subpixel.rs` together. Only eclipsed bokeh, whose near
map is built on the host, and streamed gathers still read the layers.

Moving the node bounds and child references out of the 64-byte integral nodes
measured 14% to 17% of a plain disc frame at radius 16 to 200 and 8% of a bokeh
image frame: a walk reads every node it visits, and the two trees read the
topology from one place.

Replacing the local layer's tree walk by a fixed 7x7 window gained nothing on
the plain circle and cost catseye 15%: there the per-pixel lens weight, not the
walk, is the cost, and the walk visits fewer pixels than the window.

The old RustGPU-to-WGSL path had captured-storage-pointer, nested-`continue`,
`Option` range-result and inclusive-loop failures on Metal. That translation
path is historical, not the current architecture. Its lasting lesson is to keep
storage indexing checked and traversal/results explicit, and verify behavior
with hardware oracles rather than trusting source equivalence or Naga alone.

Averaging Unified renders whose sample pattern is turned between passes does not
refine a picture: at 1080p with a radius of 64, eight passes took 630 to 880 ms and
removed 6% to 11% of the mean difference from Accurate, which itself took 160 to
540 ms. What is left is the half size, not the samples. The viewer therefore refines
from a reduced Unified over a full one to Accurate. A second render beside one that
is being stopped is no way around the wait either: at 4K it took longer than waiting.

Lens diagnostics need physically meaningful off-axis controls: a centered point
need not deform. Foreground-inverse changes must preserve far-only output; check
near/far directionality rather than demanding distinct hashes for every knob.
Clipped apertures normalize per destination. Keep independent PSF/energy/alpha
checks; a Legacy difference establishes neither correctness nor a regression.
Historical CPU stripe rounding differed by about 1.4e-5; that is not a substitute
for the required hardware full/ROI/stripe gate.
