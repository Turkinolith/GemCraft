# Shared gemstone material

Build 0.4.0-m4.10.0 places **Material** in its own strip below the index-wheel toolbar. It stays on the main cutting and expanded-render interface.

The strip provides the material preset, Refractive index, Dispersion, stone color and Specific gravity. Labels and values provide hover definitions; compact tool captions define RI/B–G the same way. See UI_TERMS.md. **Library…** opens the material/lighting library. Selecting a preset supplies RI, supported dispersion and sourced SG, while preserving your chosen stone color. RI and dispersion remain editable for the actual specimen. Editing RI does not change your chosen material name: its numeric properties are the operative values. Unknown dispersion starts at zero; unknown density is shown as unavailable.

Both optimizers use this one shared material; their old local material/RI selectors have been removed. Their headers show the shared identity and optical values. Changing the shared optical properties cancels old optimization work and discards candidates prepared with the earlier properties. Generate a fresh grid or suggestion before applying. Existing candidate previews use the current shared color/dispersion. Applying geometry never secretly changes the material.

The main renderer, live cut preview, optical image/animation exports, Light Path Viewer and Tilt Performance use the shared optical values. Printing/export workflows that take active RI also receive it. Achromatic analysis and automatic return/yield/motion scores remain D-line diagnostics: they use RI, not a new spectral or color-absorption score. Fire optimization still needs its dedicated scoring pass. Renderer dispersion retains its documented RGB-band approximation.

## Density and weights

Catalog SG defaults retain representative values inside the [Gem-A constants ranges](https://gem-a.com/wp-content/uploads/2023/11/Gemmology-Diploma-Specifications.pdf), including family approximations for beryl and grossular garnets. Peridot uses 3.34. Dioptase uses 3.32 within the [MSA measured range](https://www.handbookofmineralogy.org/pdfs/dioptase.pdf); rutile uses the [MSA measured 4.23](https://www.handbookofmineralogy.org/pdfs/rutile.pdf). These are specimen assumptions, not measurements of your stone. Rhodolite currently has no sourced catalog SG default in this increment.

Enable **Override** to enter a measured or chosen value from 0.5 to 25. Clear it to restore the material's catalog default, where one exists. A blank/invalid custom SG makes weight unavailable; the calculator does not silently substitute another stone's density. The source tooltip is shown only when the value actually matches the sourced catalog default.

Size / Yield displays the shared material/SG rather than a separate density selector. Changing SG updates mass and preserves the current estimated dimensions. Weight-driven sizing requires a known SG. Optical color, RI and dispersion do not resize the cut geometry, and SG does not change ray paths.

## Renderer and libraries

Render settings retains background, lighting, wavelength enable/count, source-shape presets, spatial AA and path limits. The stone's editable RI, dispersion and color live in the main strip. **Reset lighting** preserves shared material and render quality/path settings.

New material-library JSON includes SG and its custom flag. Existing material profiles load without requiring those fields: known names can acquire sourced catalog density; other profiles remain unknown until you enter SG. Custom SG survives library round trips. Legacy XML's `density` field stays metadata because its source values are not reliable physical SG; it is never used as a weight multiplier. Applying a saved material updates the shared material; applying lighting preserves material and SG.

Material identity, custom refractive index, dispersion, color and specific gravity are saved with each `.gemcraft` design in native format version 4. Opening a design restores them in the main strip, renderer, optimizers and weight calculator. Old versions 1–3 remain readable; files with no material receive the documented corundum default rather than a guessed material from an RI suitability range. Missing specific gravity remains unavailable. Lighting, wavelength count and other render-quality settings remain separate session/library preferences.

Material edits mark the design as changed and participate in session undo/redo. A continuous numeric edit is grouped into one undo step. Changing material leaves the cut geometry, pending cut controls and meetpoint relationships intact. Geometry candidates preserve the current material. Size / Yield ignores material-only changes when refreshing its geometry measurements, so changing density preserves the current estimated dimensions. M5 acceptance remains pending.
