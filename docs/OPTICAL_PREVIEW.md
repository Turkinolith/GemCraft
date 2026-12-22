# GPU optical preview

The gem render shows the stone as cut, traced on the graphics processor. It sits in a dock on the right below the cut controls, with its settings gear beneath the image. **Expand** fills the main viewport with an independent optical camera; **Return to dock** restores the inset, and the gear opens Render settings in both modes. Material and lighting are separate from the design's geometry; see SHARED_MATERIAL.md for the shared material.

The dock and expanded image reuse a valid pending cut or tier edit from the shaded viewport, so you see the stone as it would be after the cut. No-op, touching, missing or invalid cuts fall back to committed geometry. Framing stays based on the original rough, and camera and material state are independent. CUT/APPLY, saves, exports and analysis always use the committed design. While a new scene renders, the last completed image stays on screen; orbiting never blanks it, and only the newest requested scene is rendered next.

## Optical model

The stone is an isotropic, homogeneous dielectric in air with planar facets. Rays follow exact unpolarized dielectric Fresnel reflection, Snell refraction, total internal reflection and Beer–Lambert absorption through multiple internal reflections, computed in WGSL through wgpu. On GPUs with ray-tracing hardware, stones with 8 or more facets are traced through a hardware acceleration structure; the per-facet method remains the fallback and gives the same result. Domain geometry stays f64; rendering inputs are f32. A visible path limit caps internal reflections; it never changes on its own to chase frame rate. Wavelength-dependent dispersion is available; see DISPERSION_RENDERING.md for the RGB-band model and its limits. Birefringence, inclusions and surface roughness beyond the frost finish are not modeled.

Because the convex stone has exactly one continuing internal branch at each interface, the shader sums every escaping reflected and transmitted contribution with its exact Fresnel weight and continues the internal reflection up to the path limit. This deterministic summation replaces random lobe selection, so polished facet interiors are clean rather than noisy. Halton subpixel coverage refines facet edges. The residual maximum RGB throughput is recorded as an unresolved weight bound; it is not an absolute radiance error bound.

Reference: [PBRT 4e, Specular Reflection and Transmission](https://pbr-book.org/4ed/Reflection_Models/Specular_Reflection_and_Transmission). GemCraft uses the full Fresnel and Snell equations rather than a fitted Schlick approximation.

## Frost finish

Frosted facets use a fixed ground-glass finish. The shader perturbs the shading normal at frosted interfaces (slopes up to about 37°; rejected slopes are redrawn) and keeps the original facet planes for intersections, which spreads reflected and transmitted light as samples accumulate. It approximates the finish without measured surface calibration. Tilt Performance, Light Path Viewer and optimizer scores keep planar polished optics. See [rough dielectric optics](https://www.pbr-book.org/4ed/Reflection_Models/Rough_Dielectric_BSDF).

## Lighting

The studio light exposes azimuth, elevation, color and intensity. Its source size, neutral environment and display multiplier are fixed: broad studio lighting has a 36-degree full angular diameter, and the small fire-inspection source is about 8 degrees across. There is no separate white environment fill, so zero intensity gives a black stone and reflected highlights follow the light color.

A projected light footprint on a stage below the stone replaces a flat background and fades into black. It turns with the view; azimuth and elevation move and stretch it, intensity scales it and the light color tints it. It is an inspection cue, not a shadow or irradiance prediction. Escaped rays sample the backplate where they actually hit it.

### Light guide

The light guide appears only where the lamp lies in the background as you rotate the view. Rotate to reveal it, then drag its exposed handle or outline to move the light; Shift gives one-tenth speed. A drag continues until release even if the lamp leaves sight, and focus loss ends it. When the lamp is hidden, dragging the image orbits the camera, and the numeric azimuth and elevation controls remain available. The source is directional: the drawn distance is illustrative, not a physical lamp position.

Turn the guide off in **Render settings > Light guide**; each optimizer preview has its own **Light guide** checkbox, which moves only that preview's light. Imported lighting maps show their approximate 10%-peak-luminance contour, and the readout gives the cone diameter that holds 95% of the map's luminance. These describe the source's angular size, not gemstone roughness. The guide never appears in still or animation exports and does not affect rays, reflections or scores.

## Quality and speed

| Preset | Resolution | Antialiasing samples | Samples per update |
| --- | --- | --- | --- |
| Fast | 75% | 4 | 1 |
| Balanced | 100% | 16 | 4 |
| Fine | 100% | 64 | 8 |

Manual antialiasing ranges from 1 to 256 samples. The footer reports completed samples. Several samples are accumulated per GPU dispatch to reduce uploads and UI pacing; batches stop exactly at the target, and completed renders stop dispatching. Changing the target or batch size keeps the accumulated image; changing resolution restarts it. The reflection limit is independent of the quality presets. Device limits bound the internal image size.

Invalid designs must be repaired before optical rendering. Appearance state is not saved into the design's metadata.

## Validation

GPU tests compile and dispatch the production shader and check analytical normal-incidence Fresnel, Snell angles and critical-angle total internal reflection, convex entry and exit, absorption against path length, an independent normal-incidence slab series (agreement within 2e-6), backdrop and footprint behavior, accumulation reset and batching, and full-size offscreen images at 1280×720 and 5120×1440. These checks exclude native display pacing; they do not establish an interactive frame rate on every system.
