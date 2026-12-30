# <i class="fa-solid fa-star"></i> Quality

The **Quality** parameter (Defocus tab) has two choices: `Unified` (the default) and `Accurate`.

* `Unified` renders the places where the eye sees errors exactly: occlusion edges, the areas around in-focus surfaces and small blurs. Everywhere else it renders at half resolution, draws bright highlights as sharp discs and keeps the detail of in-focus pixels. On the test scenes it is within a fraction of a percent of `Accurate` and several times faster. Use it for both interactive work and final renders. It was called `Fast` before; projects and scripts that use that name still work.
* `Accurate` uses every source pixel everywhere and is several times slower. Where it cannot be seen it approximates: the result is typically within 0.5% of exact. Use it as a reference, or to check a shot that looks wrong in `Unified`.

<div class="compare" data-before="Unified" data-after="Accurate">
  <img src="../assets/quality_fast.jpg" alt="Unified">
  <img src="../assets/quality_accurate.jpg" alt="Accurate">
</div>

The difference between the two, amplified 8 times:

![Difference, amplified 8 times](../assets/quality_diff.jpg)

---
