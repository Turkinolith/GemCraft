Current update (0.4.0-m4.9.0): Size / Yield uses the main Material strip SG; its separate material-density selector is replaced by a read-only summary. Change or override SG in the strip. Estimated dimensions stay fixed when SG changes; missing SG makes weight unavailable. See SHARED_MATERIAL.md. Historical independent/session SG behavior below describes earlier builds.

# M3.5 Size / Yield Calculator — 0.3.0-m3.5.0

Open **Tools > Size / Yield Calculator…**. It estimates a uniformly resized version of the committed shape and its weight. It never changes geometry, angles, teeth, stored relationships, pending cuts, cameras, undo history, optical material or refractive index. Uniformly resizing the actual design remains a separate File > Scale / transform operation. No automatic application or dismissal rollback is involved.

## Dimensions, volume and mass

Width is the design-coordinate X span; length is the Y span; height is the Z span. They are axis-aligned measurements, without automatic rotation or longest-axis sorting. They support asymmetric designs and preserved imported directions. Measurements use actual regenerated geometry, with five millimeters per model unit. Invalid documents and nonclosed/degenerate solids are refused.

Volume comes from the closed solid in mm³. Weight in metric carats is `volume_mm3 * SG / 200`: 1000 mm³ per cm³ and 0.2 grams per carat. SG is a dimensionless density assumption relative to 1 g/cm³. Twenty-three named presets retain the recorded source order and rounded values in `analysis/ui_tools_sg_table.json`; they are representative values rather than measured densities for a particular stone. Custom finite positive SG is supported. Default is Quartz, SG 2.65. Optical material selection never silently supplies or changes SG, nor does changing SG affect optics.

Editing any available positive dimension sets a single scale factor against its baseline measurement. All dimensions scale linearly and volume/weight cubically. Editing weight inverts that relation with a cube root using current SG. Changing SG preserves size and recalculates weight. Invalid, zero, negative, nonfinite or overflowing estimates leave the last valid state intact and explain the failure. Zero/unavailable component heights cannot drive scale. The calculator does not predict inclusions, damage, polishing loss, rough packing, orientation optimization or manufacturing tolerances.

## Girdle, table and ratios

Separate crown, pavilion and girdle heights require at least three authored vertical girdle faces with matching level upper/lower rims and no facets crossing the band. Their heights sum to total height. Nonlevel/zero-height girdles and rough sides leave components unavailable; overall dimensions, volume, mass and available table measurements still work. No average rim or guessed boundary is substituted.

The default **%W** displays girdle thickness divided by width. This is a fixed proportion in a uniformly resized shape, so it is read-only. Switching to **mm** allows girdle thickness to drive the overall size. Independently editing the girdle percentage would change shape rather than uniform size; that behavior is not inferred from the source documentation and remains partial. Change design proportions through authoring/optimization instead.

Summary values are L/W, P/W, C/W, P/C, T/W, U/W, H/W and Volume/W³. Following the documented faceting-diagram notation, **T** is table length and **U** is table width. GemCraft uses the authored upper table's Y and X spans respectively and divides both by the stone's X width. This keeps the app's fixed design axes for asymmetric stones. A missing authored horizontal table leaves both values unavailable. H/W equals (C+G+P)/W when components are available. [GemCad User's Guide, Dimensions](https://www.gemcad.com/downloads/gemcadman.pdf)

Bounding-box fill is volume/(length×width×height), invariant under uniform scale. The separately labeled current rough retention is committed volume divided by the specified original rough volume. It refers to the current document, not to the hypothetical resized estimate or a packing/yield prediction. Neither percentage is an optical quality score.

## State and verification

Size/SG estimates persist while reopening the same design in a session. A changed authoring snapshot refreshes baseline measurements and resets estimated size; SG is retained. Invalid source changes clear stale results. **Use design size** resets only estimated size; Close dismisses the calculator. No calculator state is serialized into native designs or portable preferences in this increment. The static Caedmon Irias / FacetLab workflow credit is retained without launching a browser.

`size_yield.rs` owns measurements, ratios, density presets and invertible calculations. `size_yield_ui.rs` owns session state and numeric controls. Tests compare an analytical rectangular box and a real uniform document transform, cover every dimensional driver, cubic weight scaling, SG independence, zero/missing components, nonlevel girdles, invalid numbers and source refresh. Full-app simulated input tests operate the real controls at 1264×680 and 5120×1440 and verify byte-identical authoring, pending fields, cameras, render settings and unchanged undo state.

`offscreen_ui.rs` renders the production application, fonts, shaded viewport, optical dock and calculator through egui/wgpu to GPU textures at both sizes. Images are read back and visually inspected. It creates no OS window, injects no desktop input, captures no desktop and needs no exclusive desktop session. This validates rendering/layout, not Windows input routing, DPI behavior, native dialog integration or displayed FPS. Native interaction/startup checks for this build are intentionally pending while the user uses the computer. The regular suite and explicit optical, tilt and optimizer hardware regressions remain part of release verification. See **M3_5_0_TEST_REPORT.json** for current evidence and limitations.
