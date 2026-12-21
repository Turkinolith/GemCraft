# On-demand girdle seam checker — 0.2.0-m2.1.4

User request, 5 November 2026: identify repeating uneven girdle meets, suggest a repair, and leave intentional asymmetry/chirality alone unless the user explicitly asks. The user confirmed that the first version must preserve angles and try integer index shifts/depth changes, with every repair reviewed before applying.

## Workflow

**Check girdle symmetry…** opens an optional tool. Select rotational order, tolerance, pavilion/crown seam and a 90° girdle tier. A valid pending cut may be included. **Run check** starts a cancellable background job; ordinary cutting never triggers it. Red seam markers identify sampled mismatches. Reports say the seam differs from the requested symmetry, not that the design is geometrically invalid.

Each suggestion lists all changed tiers, exact before/after integer teeth and mm depths, unchanged angles, sampled residual and resulting design-volume change. **Preview proposal** changes only the displayed geometry and labels it as not applied. Ordinary CUT is disabled when its result would differ from the inspected check/repair geometry. **Apply this repair** changes committed source parameters in one undo step. Pending cuts remain uncommitted and retain their fields/relationships. Closing or cancelling leaves authoring data unchanged; source changes invalidate stale proposals. Applying does not create an ongoing symmetry constraint or save the design automatically.

## First search and numerical contract

`symmetry.rs` extracts edges shared by faces of the selected vertical girdle tier and authored pavilion/crown facets of the requested side. This avoids treating an intentional asymmetric crown as a pavilion-seam error. It operates on the final checked solid, including the pending cut only when selected.

For each seam segment it samples endpoints, quarter points and midpoint. Samples rotate by ±2π/N about the design Z axis; each rotated sample is compared with the closest point anywhere on the original seam segments. The maximum sampled 3D distance is reported in mm. Markers show up to eight distinct worst locations. Collinear edge subdivisions do not require nearest-vertex identity matches.

This is a **sampled rotational seam deviation**, not an exact Hausdorff bound, a flatness/area/thickness measurement, proof of chirality, or a machine-accuracy estimate. Zero/within-tolerance means the tested samples satisfy the requested rotational check. Default tolerance: 0.001 mm; permitted 0.000001–1 mm. Integer order: 2–32 and compatible with the girdle's physical gear. Maximum visible geometry: 512 faces and 512 vertices; maximum search: 256 trials.

The initial repair search changes one existing regular tier at a time. It searches integer phase alignments against equal-angle, equal-facet-count peers on the same gear, and may match an unlinked depth to a peer. Angles/gears/facet counts are fixed. Linked depths remain relationship-driven; links, stable facet identities and session history semantics are preserved. Candidates are regenerated with all dependents and the optional pending cut; invalid candidates are rejected. A partial improvement is labeled as such. Ranking prefers tolerance-satisfying results, then smaller phase/depth changes, with later-tier changes preferred on ties. Up to eight proposals are retained.

No new facets, relationships or fractional teeth are invented. No optical optimization, unconstrained angle search, global multivariable solve or general chirality repair is implemented. No suggestion means no improving change was found within this bounded search, not proof that repair is impossible. Document transforms and more general solver strategies remain separate work.

## Reported example

The screenshot shows two 45° fourfold tiers at internal offset 0.7065 and a prospective eightfold girdle. The second tooth group is 85/13/37/61. Assuming the first group is 96/24/48/72, sorted adjacent groups alternate 11 and 13 teeth rather than 12. The synthetic example in `assets/examples/Girdle Phase Mismatch.gemcraft` uses those parameters and a 4.5173 mm girdle depth. It reconstructs the visible 17-face/25-vertex, 47.24%-retained result; it is not an imported original user file.

An eightfold check measures approximately 0.120870 mm sampled seam deviation. Its preferred suggestion shifts the second tier by -1 tooth to 84/12/36/60. Both 45° angles and 3.532500 mm depths remain unchanged. The sampled residual is below 1e-8 mm. A fourfold request accepts the unchanged original pattern.

## Validation

Eight domain tests cover the phase repair, depth-only repair, already-symmetric/no-op result, intentional fourfold retention, asymmetric crown isolation, preserved meets, cancellation/incompatible input and undo/pending-cut separation. Three application tests exercise Run → Preview → Apply by actual egui pointer input, stale-result rejection and the distinction between checked committed geometry and an excluded pending cut. All 79 suite tests pass; Clippy is clean. Build-specific native and packaging evidence is recorded in the M2 test report.
