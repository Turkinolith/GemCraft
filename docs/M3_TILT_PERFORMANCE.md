# M3.3 — GPU Tilt Performance

Candidate `0.3.0-m3.3.0` adds **Tools > Tilt Performance…**. Choose a range, angular step and sampling grid, then **Run analysis**. The GPU evaluates both X and Y sweeps. Curves arrive progressively; Cancel or closing the window stops further frames. Editing geometry, RI, interface limit or analysis inputs cancels the old job and clears stale results. This tool uses the committed design, including while a separate uncommitted cut is being previewed.

The preview cycles through the computed frames. Clear **Animate preview**, scrub Frame, or click a graph to inspect a point. ISO, Cosine, Window, Head shadow and Angle rings are diagnostic image choices. Changing the image mode requires a new run. Curve visibility and Table Values change the plot without recalculating. The X and Y plots each show signed tilt angles. Graph/image/GIF exports and high-resolution animation output remain M4 work; no placeholder export buttons are shown.

## Defined model

Each pixel launches an orthographic camera ray into the same convex, ideal polished, homogeneous isotropic dielectric used by the image renderer. The shader reuses production intersection and exact Fresnel functions and follows the same Snell/TIR internal path. It sums all escaping lobe weights up to the configured interface limit. Analysis uses unit-white, nonabsorbing material to isolate cut and RI: the main stone color, selected studio light and its footprint are intentionally excluded. Main studio rendering is unchanged, including the M3.2 removal of uncontrolled white fill.

Let `h` be the dot product between an escaping ray and the observer direction for this tilt. For an escape with power weight `w`:

| Curve | Contribution |
|---|---|
| ISO Brightness | `w` if `h > 0`: equal unit illumination over the observer's hemisphere. |
| COS Brightness | `w × max(h, 0)`: cosine-weighted illumination. |
| Window | `w` if `h <= 0`: power escaping into the opposite hemisphere. |
| Head Shadow | `w` if the escape lies within the observer's half-angle cone. It is a subset of ISO. Zero degrees disables this cone. |

Window and Head Shadow are positive loss fractions, not extra scores to subtract twice from the other curves. ISO includes the directions that an observer could obstruct. In the nonabsorbing model, ISO + Window + unresolved power is approximately 1. A finite interface limit can omit residual power; it is displayed separately. These normalized brightness/coverage diagnostics are not a universal gem quality grade or a promise of source-engine numerical parity.

Angle rings classify escaping directions by their angle from the observer: 0–15° red, 15–30° cyan, 30–50° yellow and 50–90° magenta. Contributions are Fresnel-weighted and may mix colors; the opposite hemisphere is black. Diagnostic images encode unit linear values as sRGB directly, without the studio exposure/tone mapping.

Metrics are averaged over projected gem pixels only; background pixels are excluded. Dotted table curves use only pixels whose first intersection is an **authored horizontal upper facet**, normalized by that subset's pixel count. An uncut rough face is not a table. A table viewed edge-on may have no sampled pixels, leaving a gap rather than inventing a zero value. The image grid is a finite sampling approximation; increase it to examine convergence.

Camera coordinates remain in the stone frame. Positive X tilt places the observer toward +Y; positive Y tilt toward +X. The illumination hemisphere follows the fixed observer frame, which is equivalent to tilting the stone under an axisymmetric observer-centered environment.

## Bounds and state

Range is 0–90° on either side of zero; angular step is 1, 3 or 5°. Zero and exact endpoints are always included, with zero-range sweeps well defined. The UI offers 96², 128² and 256² grids. The library accepts 32–256 pixels per side. At most 362 frames and roughly 95 MB of cached RGBA images are possible. Preview animation reuses those images. Optical path depth remains independent of sampling.

One worker evaluates one GPU frame at a time. Cancelled work may finish the current dispatch/readback; its result is discarded. Snapshot keys cover geometry, authored table presence, RI, interface limit, analysis settings and diagnostic image mode. A disconnected/failed worker is reported. Analysis readback serves numerical reduction and cached diagnostic images; normal optical presentation remains GPU-texture-only. No design, pending cut, camera, material, lighting, undo or file state is edited. Analysis settings/results are session-only; optimizer sharing and persistence are future work.

Validation includes an independent parallel-slab series, GPU versus f64 ray integration at oblique incidence, symmetry and energy budgets, authored/no-table cases, zero shadow and extreme tilts. App-input checks cover 720p/ultrawide layouts and state isolation; worker tests cover cancellation, stale queued frames, completion and failure. Results and final-package native checks are recorded in `M3_3_0_TEST_REPORT.json`.
