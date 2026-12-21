Current shared-material update: 0.4.0-m4.10.0. See SHARED_MATERIAL.md. Optimizer preparation guidance and reviewed index/depth suggestions: 0.4.0-m4.11.0; see AUTO_OPTIMIZER.md, "When the girdle prevents optimization."

# M3.4 Manual Optimizer — 0.3.0-m3.4.0

The optimizer compares explicitly selected pavilion/crown tangent ratios. It changes angles and depths together, independently of uniform size scaling. It does not infer a preferred shape or assign an optical quality score.

## Workflow

Open the supplied **Examples/Optimizer Demo.gemcraft**, then **Tools > Manual Optimizer…**. The initial 5×5 grid spans 80–120% for both sides. Pavilion increases right; crown increases upward. The endpoints include 100% at the default center. Valid squares contain face-up GPU images; invalid squares explain their reason on hover. The selected square has a teal border. Select after generation finishes, or cancel computation and choose a completed square.

The **Pavilion range** bar is horizontal below the grid; the **Crown range** bar is vertical at its right. Drag either endpoint to change a limit, or drag the filled band to translate the whole range. Values cover 50–200% in 0.1-percentage-point steps, with at least one percentage point between endpoints. The two handles cannot cross; band movement retains its span and stops at the supported bounds. Noneditable percentage readouts show the chosen limits. Divisions allow 3–12. Dragging over two or more grid squares still narrows the covered ranges; an axis covering only one square keeps its previous range. Choose **Generate grid** after changing inputs. Each thumbnail has four deterministic subpixel samples; resolution decreases with divisions to bound work.

RI, dispersion and stone color follow the main Material strip. Studio lighting is copied on open; the studio/diagnostic choice remains optimizer-specific. ISO, cosine, window, head-shadow and angle-ring modes retain the same unit-white nonabsorbing D-line definitions as Tilt Performance. The candidate preview has independent orbit/zoom. Changing shared optical material properties clears old grids/candidates; generate a fresh grid before applying.

Material presets, custom RI/B–G/color and sourced/custom SG now live in the main Material strip. The optimizer has no independent material/RI override. Size/Yield uses the same material density. Geometry application preserves the shared material.

M4.2.2 follow-up verification covers real range-handle/band drags, crossing protection, preset selection and custom RI edits at 1264×680 and 5120×1440 with simulated widget input. Offscreen GPU captures include complete 25-cell production grids at both sizes. No desktop control or native FPS claim is involved.

The graph copies the standalone Tilt Performance range, sampling, selected metrics and table-only preference on open. It runs for the chosen candidate with shared RI; studio color/intensity are excluded. The copied preferences are fixed for that optimizer session. Change them in Tilt Performance and reopen the optimizer to inherit new preferences. Graphs are cached session-only; outputs remain M4.

**Apply candidate** commits only the chosen geometry, in one undo step, and resets the pending cut. It preserves main render settings and cameras. Apply is disabled for the unchanged 100%/100% candidate, invalid/stale candidates and active tier edits/meet picks. Cancel/close leave authoring and pending cuts unchanged. Changes to source authoring or optimizer inputs cancel obsolete work and discard its results. Cancellation may wait for a currently dispatched GPU operation to finish, then discards that result. No network access is used.

## Exact geometry mapping

First-pass support requires a valid finished convex design, editable integer-index tiers, at most 128 tiers/512 visible faces, and a continuous finite-height vertical girdle with level upper/lower rims. Sloping crown and pavilion surfaces must be authored. Uncut rough faces, nonlevel/zero-height girdles and preserved arbitrary import directions are refused with a reason. Convert source directions through gear review first.

Let the bottom and top girdle elevations be `b` and `t`. Leave XY unchanged. Below `b`, set `z' = b + pavilion_ratio * (z-b)`. Above `t`, set `z' = t + crown_ratio * (z-t)`. Leave the girdle unchanged. Thus `tan(new_angle) = ratio * tan(old_angle)` while each rim stays fixed. A factor above 100% makes its side taller/steeper. The table follows the crown mapping. Girdle width, outline, rim elevations, teeth, gear, IDs, construction/instruction order and original rough dimensions remain unchanged. This is separate from uniform scaling or resizing the rough.

Transform plane normals/offsets analytically, then regenerate. Resolve stored vertex meets to their exact mapped targets. For edge meets, recalculate the oriented fraction or physical millimeters on the mapped reference edge while preserving the target point. Restore relationships and regenerate again. Compare the actual visible vertices with all mapped source vertices in both directions. Reject candidates with rough overflow, disappearing tiers, changed topology or relationships that cannot transfer exactly. Never silently drop or guess a link. This strict subset is a known limitation of this increment; full source Manual Optimizer geometry parity remains partial.

## Implementation and verification

`optimizer.rs` owns exact geometry and range mapping. `optimizer_gpu.rs` uses the production weighted optical shader for small images. `optimizer_ui.rs` owns cancellable workers, stale-input stamps, textures and candidate state. Diagnostic rotation uses a separate entry point appended to the existing tilt shader; main rendering defaults to the unchanged studio path. Selection rebuilds one document instead of caching up to 144 full document histories.

Domain tests cover independent factors, outline/girdle/teeth/rough/history preservation, percentage/mm meets, refused geometry/overflow, grid direction and range narrowing. Application tests cover open/Cancel at 1264×680 and 5120×1440, stale jobs, invalid cells, Apply guards and one-step Undo/Redo. Explicit hardware tests check changed thumbnail images, colored-light channel isolation, analytical diagnostic energy and repeated studio/diagnostic pipeline switching. Current native actions, package hashes and limitations are recorded in **M3_4_0_TEST_REPORT.json**. Native FPS and full milestone acceptance remain unverified.

Native verification exposed blue edge strokes extending beyond near-edge-on facets. The shaded viewport now cleans collapsed screen-space points and draws acute projected facets with a triangle fill and separate bounded edge segments. Ordinary facets keep their antialiased polygon path. A regression test tessellates both the original example and an optimized candidate and checks that generated vertices stay within a bounded margin of each facet. This changes display paths only; geometry, cuts and optical transport are unchanged.
