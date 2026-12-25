# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.0](https://github.com/opendefocus/opendefocus/compare/v0.4.1...v0.5.0) - 2026-12-25

### Added

- *(opendefocus)* show the whole rainbow in the bands of shimmer ([#516](https://github.com/opendefocus/opendefocus/pull/516))
- *(opendefocus)* place water drops with an image, or supply them as a height map ([#501](https://github.com/opendefocus/opendefocus/pull/501))
- *(opendefocus)* cut layers in front of focus by the layers in front of them ([#492](https://github.com/opendefocus/opendefocus/pull/492))
- *(opendefocus-ofx)* add OpenDefocus Layered for several images with their own depth ([#488](https://github.com/opendefocus/opendefocus/pull/488))
- *(opendefocus)* defocus several layers together ([#487](https://github.com/opendefocus/opendefocus/pull/487))
- *(opendefocus)* add lens dirt ([#478](https://github.com/opendefocus/opendefocus/pull/478))
- tell about a newer release in the command line and the viewer ([#441](https://github.com/opendefocus/opendefocus/pull/441))
- *(opendefocus)* add lens presets ([#437](https://github.com/opendefocus/opendefocus/pull/437))
- *(opendefocus)* let the blur of water drops follow the focus ([#454](https://github.com/opendefocus/opendefocus/pull/454))
- *(opendefocus)* show the bokeh, a bokeh grid or the focus ([#429](https://github.com/opendefocus/opendefocus/pull/429))
- *(opendefocus)* set where the catseye starts and let the f-stop shape the bokeh ([#428](https://github.com/opendefocus/opendefocus/pull/428))
- *(opendefocus)* add vignetting ([#427](https://github.com/opendefocus/opendefocus/pull/427))
- *(opendefocus)* choose the colours of axial aberration ([#426](https://github.com/opendefocus/opendefocus/pull/426))
- *(opendefocus)* add focus tilt ([#425](https://github.com/opendefocus/opendefocus/pull/425))
- *(opendefocus)* show the scene sharp in water drops ([#422](https://github.com/opendefocus/opendefocus/pull/422))
- *(opendefocus)* ease the highlight boost off on large bright areas ([#420](https://github.com/opendefocus/opendefocus/pull/420))
- *(opendefocus)* add coma ([#415](https://github.com/opendefocus/opendefocus/pull/415))
- *(opendefocus)* add a wet lens ([#418](https://github.com/opendefocus/opendefocus/pull/418))
- *(opendefocus)* add water drops on the lens ([#389](https://github.com/opendefocus/opendefocus/pull/389))
- *(opendefocus)* add field curvature ([#387](https://github.com/opendefocus/opendefocus/pull/387))
- *(opendefocus)* export the error type ([#383](https://github.com/opendefocus/opendefocus/pull/383))
- *(ofx)* stop a running render when the host aborts ([#371](https://github.com/opendefocus/opendefocus/pull/371))
- *(opendefocus)* add shimmer inside the bokeh ([#339](https://github.com/opendefocus/opendefocus/pull/339))
- *(opendefocus)* add highlight boost and remove the Gamma parameter ([#344](https://github.com/opendefocus/opendefocus/pull/344))
- *(bokeh-creator)* [**breaking**] add onion rings to the generated bokeh ([#343](https://github.com/opendefocus/opendefocus/pull/343))

### Fixed

- *(opendefocus)* compile shaders one after the other without a graphics card ([#524](https://github.com/opendefocus/opendefocus/pull/524))
- *(opendefocus)* hide lights where their rays cross a blurred surface in between ([#519](https://github.com/opendefocus/opendefocus/pull/519))
- *(opendefocus)* smooth the stair steps of sharp silhouettes ([#522](https://github.com/opendefocus/opendefocus/pull/522))
- *(opendefocus)* keep lights even beside the frame edge on sloping surfaces ([#520](https://github.com/opendefocus/opendefocus/pull/520))
- *(opendefocus)* draw no specks around lamps and no mesh in large discs in Unified ([#515](https://github.com/opendefocus/opendefocus/pull/515))
- *(opendefocus)* keep the direction of catseye and astigmatism at any Gamma ([#513](https://github.com/opendefocus/opendefocus/pull/513))
- *(opendefocus)* turn the bokeh of water drops like the rest of the foreground ([#496](https://github.com/opendefocus/opendefocus/pull/496))
- *(opendefocus)* size the blocks of large frames by their largest one ([#475](https://github.com/opendefocus/opendefocus/pull/475))
- *(opendefocus)* keep a light behind a step in depth hidden ([#472](https://github.com/opendefocus/opendefocus/pull/472))
- *(opendefocus)* draw no bright dots from small bumps in the depth beside a silhouette ([#471](https://github.com/opendefocus/opendefocus/pull/471))
- *(opendefocus)* turn the shape of the bokeh in front of the focus ([#463](https://github.com/opendefocus/opendefocus/pull/463))
- *(opendefocus)* draw a very bright lamp as one light ([#462](https://github.com/opendefocus/opendefocus/pull/462))
- *(opendefocus)* keep a sharp light beside a blurred foreground in one place ([#460](https://github.com/opendefocus/opendefocus/pull/460))
- *(opendefocus)* draw the discs of larger lights without steps and dots ([#458](https://github.com/opendefocus/opendefocus/pull/458))
- *(opendefocus)* tell a thin strip near the focus from a slope through it ([#451](https://github.com/opendefocus/opendefocus/pull/451))
- *(opendefocus)* render in the web viewer again ([#432](https://github.com/opendefocus/opendefocus/pull/432))
- *(opendefocus)* mirror catseye and barndoors in front of focus ([#421](https://github.com/opendefocus/opendefocus/pull/421))
- *(opendefocus)* continue blurred near surfaces behind blurred foregrounds ([#413](https://github.com/opendefocus/opendefocus/pull/413))
- *(opendefocus)* remove black specks beside small bright lights in Fast ([#411](https://github.com/opendefocus/opendefocus/pull/411))
- *(opendefocus)* keep the light of a blurred lamp inside its disc in Fast ([#401](https://github.com/opendefocus/opendefocus/pull/401))
- *(opendefocus)* keep surfaces behind a blurred silhouette when they pass the focus ([#397](https://github.com/opendefocus/opendefocus/pull/397))
- *(opendefocus)* keep small lights behind a blurred foreground from fanning out ([#394](https://github.com/opendefocus/opendefocus/pull/394))
- *(opendefocus)* centre the lens effects on the image by default ([#385](https://github.com/opendefocus/opendefocus/pull/385))
- *(opendefocus)* draw no bright dots on sharp silhouettes ([#382](https://github.com/opendefocus/opendefocus/pull/382))
- *(opendefocus)* draw no dark lines where a hidden far surface leaves the focus ([#351](https://github.com/opendefocus/opendefocus/pull/351))
- *(opendefocus)* turn astigmatism in front of the focus ([#349](https://github.com/opendefocus/opendefocus/pull/349))
- *(opendefocus)* make depth tiles match the full frame and keep alpha between 0 and 1 ([#345](https://github.com/opendefocus/opendefocus/pull/345))
- *(test)* store the scene CoC with the sign the renderer expects ([#346](https://github.com/opendefocus/opendefocus/pull/346))
- *(opendefocus)* draw lights beside the frame edge as uniform discs ([#350](https://github.com/opendefocus/opendefocus/pull/350))
- *(opendefocus)* report every GPU pass the system aborts and split long gathers ([#354](https://github.com/opendefocus/opendefocus/pull/354))
- *(opendefocus)* keep the colour of pixels where a surface crosses the focus ([#348](https://github.com/opendefocus/opendefocus/pull/348))
- *(opendefocus)* keep the coverage of slightly blurred transparent foreground in Accurate ([#347](https://github.com/opendefocus/opendefocus/pull/347))
- *(opendefocus)* build without the wgpu feature ([#341](https://github.com/opendefocus/opendefocus/pull/341))

### Other

- say that the film is rendered without layers ([#530](https://github.com/opendefocus/opendefocus/pull/530))
- show the lens presets and layers in the README ([#526](https://github.com/opendefocus/opendefocus/pull/526))
- show every lens effect in the wizard scene ([#511](https://github.com/opendefocus/opendefocus/pull/511))
- *(opendefocus)* compile the shaders of the first render at the same time, and say so ([#508](https://github.com/opendefocus/opendefocus/pull/508))
- name Nuke as a host in the README and docs ([#503](https://github.com/opendefocus/opendefocus/pull/503))
- invite people to open issues and pull requests ([#498](https://github.com/opendefocus/opendefocus/pull/498))
- *(opendefocus)* let free cores take the next piece of host work ([#491](https://github.com/opendefocus/opendefocus/pull/491))
- *(opendefocus)* keep the GPU busy while Unified draws its highlights ([#489](https://github.com/opendefocus/opendefocus/pull/489))
- *(opendefocus)* weigh nodes across a bokeh edge in 16 reads ([#485](https://github.com/opendefocus/opendefocus/pull/485))
- *(opendefocus)* solve the spherical aberration of a disc in one step ([#483](https://github.com/opendefocus/opendefocus/pull/483))
- *(opendefocus)* render spherical and axial aberration together up to three times faster ([#473](https://github.com/opendefocus/opendefocus/pull/473))
- *(opendefocus)* drop the unused distance to the foreground edge ([#466](https://github.com/opendefocus/opendefocus/pull/466))
- *(opendefocus)* walk the potential disc once for all colours ([#448](https://github.com/opendefocus/opendefocus/pull/448))
- revise the README and let people render its header ([#455](https://github.com/opendefocus/opendefocus/pull/455))
- *(opendefocus)* draw the highlight discs of Unified on the GPU ([#439](https://github.com/opendefocus/opendefocus/pull/439))
- animate the README header ([#424](https://github.com/opendefocus/opendefocus/pull/424))
- *(opendefocus)* stop asking for the aperture's range per node ([#392](https://github.com/opendefocus/opendefocus/pull/392))
- *(opendefocus)* prepare only the context astigmatism can reach ([#388](https://github.com/opendefocus/opendefocus/pull/388))
- *(opendefocus)* check that lens effects are centred on the frame ([#386](https://github.com/opendefocus/opendefocus/pull/386))
- *(opendefocus)* draw lens-shaped highlights faster ([#374](https://github.com/opendefocus/opendefocus/pull/374))
- *(opendefocus)* keep Unified fast with many bright pixels ([#373](https://github.com/opendefocus/opendefocus/pull/373))
- *(opendefocus)* keep the GPU working buffers between frames ([#370](https://github.com/opendefocus/opendefocus/pull/370))
- *(ofx)* share one renderer between all nodes in a comp ([#369](https://github.com/opendefocus/opendefocus/pull/369))
- *(opendefocus)* reuse the upload and readback buffers between frames ([#367](https://github.com/opendefocus/opendefocus/pull/367))
- *(opendefocus)* compile the inverted foreground into the gather ([#360](https://github.com/opendefocus/opendefocus/pull/360))
- *(opendefocus)* keep the prepared layers of a block on the GPU ([#359](https://github.com/opendefocus/opendefocus/pull/359))
- *(deps)* bump wgpu from 30.0.2 to 31.0.1 ([#327](https://github.com/opendefocus/opendefocus/pull/327))
- *(opendefocus)* shorten the host work around the gather ([#356](https://github.com/opendefocus/opendefocus/pull/356))
- *(opendefocus)* check an HDR source through a custom aperture ([#352](https://github.com/opendefocus/opendefocus/pull/352))
- *(opendefocus)* describe the crate by what it does on crates.io ([#333](https://github.com/opendefocus/opendefocus/pull/333))

## [0.4.1](https://github.com/opendefocus/opendefocus/compare/v0.4.0...v0.4.1) - 2026-12-12

### Fixed

- *(opendefocus)* keep sharp silhouettes clean when depth and colour do not match exactly ([#310](https://github.com/opendefocus/opendefocus/pull/310))

## [0.4.0](https://github.com/opendefocus/opendefocus/compare/v0.3.5...v0.4.0) - 2026-12-11

### Added

- *(opendefocus)* add lateral chromatic aberration ([#306](https://github.com/opendefocus/opendefocus/pull/306))
- *(opendefocus)* add spherical aberration ([#305](https://github.com/opendefocus/opendefocus/pull/305))
- *(opendefocus)* add diffusion and bloom post effects ([#303](https://github.com/opendefocus/opendefocus/pull/303))
- *(opendefocus)* [**breaking**] make the unified render the default quality ([#261](https://github.com/opendefocus/opendefocus/pull/261))
- *(opendefocus)* render Fast's occlusion edges and focus transitions exactly ([#244](https://github.com/opendefocus/opendefocus/pull/244))

### Fixed

- *(opendefocus)* turn the astigmatic warp with the source's direction ([#298](https://github.com/opendefocus/opendefocus/pull/298))
- *(opendefocus)* draw lens-shaped highlights near the frame edge as Accurate does ([#296](https://github.com/opendefocus/opendefocus/pull/296))
- *(opendefocus)* squeeze negative astigmatism along the other axis ([#290](https://github.com/opendefocus/opendefocus/pull/290))
- *(opendefocus)* draw highlight discs near the frame edge as Accurate does ([#289](https://github.com/opendefocus/opendefocus/pull/289))
- *(opendefocus)* keep unified near blur and highlights where Accurate puts them ([#279](https://github.com/opendefocus/opendefocus/pull/279))
- *(opendefocus)* match Accurate over large plain-disc blurs in the unified render ([#273](https://github.com/opendefocus/opendefocus/pull/273))
- *(opendefocus)* scatter only the colour of Fast's highlights ([#258](https://github.com/opendefocus/opendefocus/pull/258))
- *(opendefocus)* choose Fast's path from the whole image, not the tile ([#260](https://github.com/opendefocus/opendefocus/pull/260))
- *(opendefocus)* render small blurs exactly in Fast ([#256](https://github.com/opendefocus/opendefocus/pull/256))
- *(opendefocus)* composite the layers per channel under axial aberration ([#253](https://github.com/opendefocus/opendefocus/pull/253))
- *(opendefocus)* fade the background continuation out towards its reach ([#250](https://github.com/opendefocus/opendefocus/pull/250))
- *(opendefocus)* draw one Fast highlight disc per full-size pixel ([#248](https://github.com/opendefocus/opendefocus/pull/248))
- *(opendefocus)* draw Fast highlights behind generated and image apertures ([#238](https://github.com/opendefocus/opendefocus/pull/238))
- *(opendefocus)* draw Fast highlights with the lens effects' shapes ([#236](https://github.com/opendefocus/opendefocus/pull/236))
- *(opendefocus)* fill only the local layer's geometric gap with a gathered centre in Accurate ([#235](https://github.com/opendefocus/opendefocus/pull/235))

### Other

- *(opendefocus)* gather astigmatism within the reach of its warp ([#288](https://github.com/opendefocus/opendefocus/pull/288))
- *(opendefocus)* warp an astigmatic sample once for its three weights ([#282](https://github.com/opendefocus/opendefocus/pull/282))
- *(opendefocus)* weigh image aperture edges inside the disc in one block ([#281](https://github.com/opendefocus/opendefocus/pull/281))
- *(opendefocus)* derive axial channel scales once and skip unreachable support weights ([#275](https://github.com/opendefocus/opendefocus/pull/275))
- *(opendefocus)* read a full-frame exact block in place ([#270](https://github.com/opendefocus/opendefocus/pull/270))
- *(opendefocus)* check source opacity in parallel bands, once ([#269](https://github.com/opendefocus/opendefocus/pull/269))
- *(opendefocus)* weigh the channels of an axial disc at once ([#268](https://github.com/opendefocus/opendefocus/pull/268))
- *(opendefocus)* pack jump-flood seeds into one word each ([#267](https://github.com/opendefocus/opendefocus/pull/267))
- *(opendefocus)* parallelize the CPU work after a gather ([#266](https://github.com/opendefocus/opendefocus/pull/266))
- *(opendefocus)* read generated apertures as one channel ([#264](https://github.com/opendefocus/opendefocus/pull/264))
- *(opendefocus)* weigh the channels of a lens sample in one vector expression ([#265](https://github.com/opendefocus/opendefocus/pull/265))
- *(opendefocus)* gather Fast's exact fade-out zone at every second pixel ([#263](https://github.com/opendefocus/opendefocus/pull/263))
- *(opendefocus)* specialize Fast's sampled gather per lens feature ([#242](https://github.com/opendefocus/opendefocus/pull/242))
- *(opendefocus)* read the WGSL shaders at run time with the dev-shaders feature ([#240](https://github.com/opendefocus/opendefocus/pull/240))

## [0.3.5](https://github.com/opendefocus/opendefocus/compare/v0.3.4...v0.3.5) - 2026-12-09

### Fixed

- *(opendefocus)* keep Fast's silhouette blocks out of focus ([#227](https://github.com/opendefocus/opendefocus/pull/227))
- *(opendefocus)* keep the far probe of a focused surface on its own pixel ([#225](https://github.com/opendefocus/opendefocus/pull/225))
- *(opendefocus)* sample the whole border pixel in Fast's gather ([#223](https://github.com/opendefocus/opendefocus/pull/223))
- *(opendefocus)* dim Fast highlights behind a blurred foreground instead of cutting them ([#212](https://github.com/opendefocus/opendefocus/pull/212))
- *(opendefocus)* blend the background continuation behind thin foregrounds ([#209](https://github.com/opendefocus/opendefocus/pull/209))

### Other

- *(opendefocus)* classify and prepare a frame in one submission ([#229](https://github.com/opendefocus/opendefocus/pull/229))
- *(opendefocus)* fade Fast's restored detail like a disc ([#219](https://github.com/opendefocus/opendefocus/pull/219))
- *(opendefocus)* upsample Fast by blur similarity ([#216](https://github.com/opendefocus/opendefocus/pull/216))
- *(opendefocus)* keep small bright points intact in Fast ([#214](https://github.com/opendefocus/opendefocus/pull/214))
- *(opendefocus)* extract Fast highlights in parallel ([#211](https://github.com/opendefocus/opendefocus/pull/211))
- *(opendefocus)* cheaper input conversion per frame ([#204](https://github.com/opendefocus/opendefocus/pull/204))
- *(opendefocus)* keep the aperture texture and bounds on the GPU between frames ([#202](https://github.com/opendefocus/opendefocus/pull/202))
- *(opendefocus)* reuse the aperture between frames ([#197](https://github.com/opendefocus/opendefocus/pull/197))
- *(opendefocus)* keep the prepared layers on the GPU for the gather ([#199](https://github.com/opendefocus/opendefocus/pull/199))

## [0.3.4](https://github.com/opendefocus/opendefocus/compare/v0.3.3...v0.3.4) - 2026-12-07

### Fixed

- *(opendefocus)* make the WGSL shaders valid for browsers ([#193](https://github.com/opendefocus/opendefocus/pull/193))

### Other

- show the Python package in the README ([#187](https://github.com/opendefocus/opendefocus/pull/187))
- *(deps)* bump rstest from 0.28.0 to 0.29.1 ([#182](https://github.com/opendefocus/opendefocus/pull/182))

## [0.3.3](https://github.com/opendefocus/opendefocus/compare/v0.3.2...v0.3.3) - 2026-12-06

### Added

- *(python)* add the opendefocus Python package ([#172](https://github.com/opendefocus/opendefocus/pull/172))

## [0.3.2](https://github.com/opendefocus/opendefocus/compare/v0.3.1...v0.3.2) - 2026-12-05

### Fixed

- integrate axial aberration through image apertures ([#170](https://github.com/opendefocus/opendefocus/pull/170))
- invert the barndoors at a negative amount ([#169](https://github.com/opendefocus/opendefocus/pull/169))
- accept negative lens effect amounts ([#167](https://github.com/opendefocus/opendefocus/pull/167))

### Other

- skip the axial potential walk inside fully occupied foreground ([#164](https://github.com/opendefocus/opendefocus/pull/164))
- skip the potential walk inside fully occupied foreground ([#161](https://github.com/opendefocus/opendefocus/pull/161))
- walk the far layer in the far occlusion pass ([#160](https://github.com/opendefocus/opendefocus/pull/160))
- bound the local walk of clipping lens effects by distance ([#159](https://github.com/opendefocus/opendefocus/pull/159))
- compute the astigmatic rotation once per pixel ([#158](https://github.com/opendefocus/opendefocus/pull/158))
- widen astigmatic node bounds only where the leaf drops the offset ([#157](https://github.com/opendefocus/opendefocus/pull/157))
- walk the axial potential disc once per radius ([#155](https://github.com/opendefocus/opendefocus/pull/155))
- weigh barndoor-cut disc edge nodes in blocks ([#153](https://github.com/opendefocus/opendefocus/pull/153))
- build the integral trees on the GPU ([#152](https://github.com/opendefocus/opendefocus/pull/152))
- weigh image aperture nodes across the disc edge once ([#151](https://github.com/opendefocus/opendefocus/pull/151))

## [0.3.1](https://github.com/opendefocus/opendefocus/compare/v0.3.0...v0.3.1) - 2026-12-04

### Added

- *(release)* publish macOS installers ([#139](https://github.com/opendefocus/opendefocus/pull/139))

## [0.3.0](https://github.com/opendefocus/opendefocus/compare/v0.2.3...v0.3.0) - 2026-12-04

### Added

- *(non-uniform)* add eclipsed bokeh ([#109](https://github.com/opendefocus/opendefocus/pull/109))

### Fixed

- *(pixel-aspect)* squeeze the bokeh by the pixel aspect again ([#130](https://github.com/opendefocus/opendefocus/pull/130))
- *(aperture)* keep the proportions of non-square apertures ([#128](https://github.com/opendefocus/opendefocus/pull/128))
- return an error when the system aborts the gather on the GPU ([#122](https://github.com/opendefocus/opendefocus/pull/122))
- *(non-uniform)* test smaller far nodes with one eclipse ray ([#120](https://github.com/opendefocus/opendefocus/pull/120))
- *(non-uniform)* keep continued highlights hidden behind eclipsing foregrounds ([#118](https://github.com/opendefocus/opendefocus/pull/118))

### Other

- highlight the README library example as Rust ([#124](https://github.com/opendefocus/opendefocus/pull/124))
- make the README short and user focused ([#115](https://github.com/opendefocus/opendefocus/pull/115))
- weigh nodes at disc edges in blocks ([#107](https://github.com/opendefocus/opendefocus/pull/107))
- read 2x2 blocks in disc gathers with lens effects ([#105](https://github.com/opendefocus/opendefocus/pull/105))
- aggregate image aperture nodes within an error bound ([#104](https://github.com/opendefocus/opendefocus/pull/104))

## [0.2.3](https://github.com/opendefocus/opendefocus/compare/v0.2.2...v0.2.3) - 2026-12-02

### Fixed

- *(renderer)* remove lines and blocks from the background fill ([#97](https://github.com/opendefocus/opendefocus/pull/97))

### Other

- *(renderer)* read and weigh boundary blocks of the plain disc at once ([#102](https://github.com/opendefocus/opendefocus/pull/102))
- *(renderer)* run the full-frame host loops on several threads ([#101](https://github.com/opendefocus/opendefocus/pull/101))
- *(renderer)* compile the exact gather pipelines at the same time ([#100](https://github.com/opendefocus/opendefocus/pull/100))
- *(renderer)* keep only sums in the integral tree nodes ([#98](https://github.com/opendefocus/opendefocus/pull/98))
- *(renderer)* drop the aperture range query from image aperture walks ([#92](https://github.com/opendefocus/opendefocus/pull/92))
- *(renderer)* skip the fused front walk in tiles no near source reaches ([#84](https://github.com/opendefocus/opendefocus/pull/84))
- *(renderer)* specialize the streamed gather and share its walks with the block gather ([#83](https://github.com/opendefocus/opendefocus/pull/83))
- *(renderer)* build both integral trees in one pass and upload without zero-fill ([#81](https://github.com/opendefocus/opendefocus/pull/81))
- *(renderer)* specialize the exact gather per lens feature ([#78](https://github.com/opendefocus/opendefocus/pull/78))

## [0.2.2](https://github.com/opendefocus/opendefocus/compare/v0.2.1...v0.2.2) - 2026-10-25

### Fixed

- *(ci)* use the Natron Windows archive and make a test type unambiguous on Windows

## [0.2.1](https://github.com/opendefocus/opendefocus/compare/v0.2.0...v0.2.1) - 2026-10-24

### Fixed

- *(render)* make the far occlusion and the front hand-over continuous
- *(render)* blend a nearly fully hidden far gather to the far surface colour
- *(render)* hide the far background behind less blurred far surfaces
- *(render)* remove the sharp line and ticks at the focal plane

### Other

- *(render)* tidy far occlusion and Fast composite code

## [0.2.0](https://github.com/opendefocus/opendefocus/compare/v0.1.10...v0.2.0) - 2026-10-23

### Added

- add Nuke version to 12 and higher

### Fixed

- build opendefocus without the wgpu feature
- *(shader)* avoid pointers to struct members so the SPIR-V writer accepts Accurate
- sample points are now determined circular to prevent unnecessary calculations and fix the simple shape to be circular
- Change donate url

### Other

- rewrite the user guide for the OpenFX plugin
- [**breaking**] replace the Nuke plugin crates with the WGPU renderer
- update readme
- update packages to 0.1.10
- release v0.1.9
- Merge pull request '#24: Fix simple shape to be circular when using depth' ([#57](https://github.com/opendefocus/opendefocus/pull/57)) from 24-fix-simple-shape-to-be-circular-when-using-depth into main
- array resizing to always render in 4 channels internally
- release v0.1.8
- add optional protoc build to compile protobuf only on linux builds
- release v0.1.7
- add donate button in plugin and in readme
- add issues badge and change order
- release v0.1.6
- Set release version from 13+
- release v0.1.5
- Add downloads table and changelog page to documentation, add examples and switch interface to expect a ArrayViewMut instead of a reference
- Add metadata and switch input arrayviewmut object to be the object itself instead of a mut ref of arrayviewmut
- Update to 0.1.4
- Remove dev dependency in opendefocus crate and set futures to minor version
- release v0.1.3
- Revert link buttons
- Update changelog link
- Update to 0.1.2
- Remove build dependencies opendefocus crate
- Update crates/opendefocus/CHANGELOG.md
- release v0.1.1
- Set glam to 0.30
- Move shaders and remove doc include
- Set hard version in cargo.toml for crate deps
- Update changelog link
- Remove deny.toml
- Merge pull request 'Set crate package parameters' ([#18](https://github.com/opendefocus/opendefocus/pull/18)) from develop into main
- Set crate package parameters
- Merge pull request 'Set kernel, shared, datastructure as publishable crates' ([#16](https://github.com/opendefocus/opendefocus/pull/16)) from develop into main
- Set kernel, shared, datastructure as publishable crates
- Update crates/opendefocus/CHANGELOG.md
- release v0.1.0
- Fix argument in cargo xtask in readme
- Fix username and headers
- Update badge
- Add christmas header and add readme
- Fix release docs and switch to codeberg releases
- Simplify compilation
- Add install of uv for test and add pytest as dev dependency
- Add shader wgsl source in subfolder for crate publication
- Initial commit

### Changed

- **Breaking:** the Nuke plugin is replaced by an OpenFX plugin (`opendefocus-ofx`). Rendering now goes through a native WGPU renderer (Vulkan/Metal) instead of the previous kernel crates; there is no CPU or legacy fallback.
- Quality has two modes: `Fast` (renders at half resolution with sampled gathers and exact discs for bright highlights with a plain aperture, about 3x faster than the old Low and 15x or more faster than Accurate on 1080p frames, within roughly 50 dB PSNR of Accurate on the test scenes) and `Accurate` (exact, default). `Low`, `Medium`, `High`, `Custom` and the Samples parameter are removed.
- The user guide is rewritten for the OpenFX plugin.

### Added

- OpenFX plugin with tiled rendering and an optional camera input.
- `opendefocus-cli`, a command line renderer, and `opendefocus-ui`, a viewer.
- Linux and Windows OFX installers.
- `circle-of-confusion`, `bokeh-creator` and `image-ndarray` crates inside the workspace.
- `cargo xtask` automation for building, testing, benchmarking and packaging, plus CI for tests, Natron host rendering, PR render previews and releases.
- Contributing guide and architecture notes.

### Removed

- The `opendefocus-nuke`, `opendefocus-kernel`, `opendefocus-shared`, `opendefocus-datastructure` and `spirv-cli-build` crates.

### Fixed

- Building `opendefocus` without the `wgpu` feature.
- Accurate shaders failing SPIR-V validation because of pointers to struct members.

## [0.1.10](https://codeberg.org/opendefocus/opendefocus/releases/tag/v0.1.10) - 2026-01-29

### Fixed

- #62: fix focal point causing the Nuke node to be corrupted when direct math is selected


## [0.1.9](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.8...v0.1.9) - 2026-01-23

### Added
- #2 Up to 4 channels renders are now supported.

### Fixed

- #24 simple shape being circular when in background in depth mode. Now prevents samples determined by circular distance, this results in a small performance boost as well.
- #23 preview filter is enabled again and the crash is fixed

## [0.1.8](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.7...v0.1.8) - 2026-01-10

### Fixed

- Fix #47 which did not find the right symbols on Linux ([pr #53](https://codeberg.org/opendefocus/opendefocus/pulls/53))

## [0.1.7](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.6...v0.1.7) - 2026-01-08

### Added

- Documentation button in plugin
- Donate button in plugin and readme

### Fixed

- #47 'wrong version' and #45 'The specified procedure could note be found' because of a caching during the build step of the plugin. Plugin should now load correctly.
- filter preview is now temporarily disabled, because it is blocked by #23

## [0.1.6](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.5...v0.1.6) - 2025-12-31

### Added

- Nuke 13

## [0.1.5](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.4...v0.1.5) - 2025-12-30

### Added

- Add Nuke 14 and add [downloads](https://opendefocus.codeberg.page/download.html) page to documentation

## [0.1.4](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.3...v0.1.4) - 2025-12-25

### Fixed

- Fix Nuke release CI build

## [0.1.3](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.2...v0.1.3) - 2025-12-25

### Added

- Add license.md to release package

## [0.1.2](https://codeberg.org/opendefocus/opendefocus/compare/v0.1.1...v0.1.2) - 2025-12-25

### Fixed

- Simplify build process

## [0.1.1](https://codeberg.org/opendefocus/opendefocus/releases/tag/v0.1.1) - 2025-12-25

### Added

- Add Nuke 15 and 16

## [0.1.0](https://codeberg.org/opendefocus/opendefocus/releases/tag/opendefocus-datastructure-v0.1.0) - 2025-12-24

### Added

- Initial release
