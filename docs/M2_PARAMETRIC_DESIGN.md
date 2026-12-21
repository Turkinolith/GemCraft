# M2 parametric design — requirements refinement

Status: requirements locked on 5 November 2026. All 15 questions and the two final follow-ups are answered. M2.1 candidate 0.2.0-m2.1.5 implements the first delivery increment; M2.2/M2.3 and full milestone acceptance remain pending. Evidence and limits are in M2_TEST_REPORT.md. Remaining algorithm, tolerance and file-format details are engineering decisions within this scope.

## Confirmed scope

Meetpoint relationships must be stored as part of a GemCraft design, rather than discarded after positioning a plane. Editing a driving parameter should regenerate dependent cuts using those relationships. Native save/load and recovery must preserve the relationships. The user requested a question round before locking M2 and beginning implementation.

Existing decisions remain in force: integer physical index teeth, explicit invalid-symmetry handling, higher-precision internal geometry with 0.01-degree angle controls, Rust/Windows x64, portable/offline operation, one design per window and build-specific evidence/user milestone review. A solver must not invent fractional index positions to satisfy a meet.

The M2 baseline still includes adjustable rough proportions, tier/facet editing, transforms, metadata, native persistence/recovery, GCS/GEM/ASC imports and basic browser/preferences. Parametric constraints extend that milestone; they do not silently remove its existing requirements.

## Confirmed product decisions

The numbered items correspond to the user-facing question round. Answers 1–10 were recorded on 4 November; answers 11–15 and the final follow-ups were confirmed on 5 November 2026. These decisions supersede the earlier recommendations.

1. **Answered — relationship targets.** Existing vertices, positions along edges and one-/two-point meets are sufficient. The user follows meetpoint faceting: choose integer index and cutting angle, then cut until meets reach the selected position along an edge. Additional facet-center/arbitrary-point tools are not required by this answer.
2. **Answered — creating relationships.** Persistent links are the default, with the previously proposed explicit one-time snap option accepted. Changes that make a tier invalid must produce a warning.
3. **Answered — driving versus solved values.** During an angle edit, the user-selected angle drives depth recalculation. Preserve that angle and recompute depth where the relationships and design can remain valid. If this cannot be recalculated validly, warn and let the user adjust depth. Do not silently change the angle, index or gear to manufacture a solution. Per answer 7, an override that leaves a relationship unmet remains invalid until repaired or deleted; it does not automatically detach the relationship. Automatic angle solving from two points is not approved by this answer.
4. **Answered — edit scope.** Edits affect the whole tier by default. The final follow-up confirms an explicit "make this facet independent" operation in M2, permitting individual/asymmetric editing without making that the default behavior.
5. **Answered — dependency direction.** Tiers are layered, with earlier tiers driving later ones; circular/mutual dependencies are unnecessary for M2. Dependencies can branch and cross pavilion/crown sections. Flipping the stone does not reset the dependency information. The user's example is P1 → P2(girdle) → P3 → P4, with C1 also depending on P2.
6. **Answered — disappearing targets.** A relationship whose referenced edge/vertex disappears is invalid and must be made valid or deleted. Retain and identify the invalid record; do not continue through an invisible construction target or silently substitute a nearby feature.
7. **Answered — driven fields and conflicts.** An unmet/conflicting relationship or affected tier is invalid and must be made valid or deleted. A manual depth override does not silently detach or satisfy the original meet. Invalidity must be visible and propagated to dependent tiers that cannot be evaluated. Preserve authoring records for repair/deletion; never present failed regeneration as valid geometry. The precise draft/last-valid display and persistence details remain engineering/UI contracts, not an approved automatic discard policy.
8. **Answered — deleting a parent.** Try to re-parent affected relationships to the previous tier if possible; otherwise mark them invalid. Re-parenting must produce a valid, unambiguous target and satisfy the relationship, with no dependency cycle; failed or ambiguous attempts stay invalid. Do not auto-delete dependents or silently detach their links. The final follow-up confirms that "previous tier" means the deleted parent's immediate predecessor in construction order, independent of cutting-instruction order.
9. **Answered — instruction order.** Keep cutting-instruction order separate from design dependencies. Reordering instructions does not rewrite relationships; report physically invalid cutting sequences.
10. **Answered — units and edge positions.** Use millimeters with a 10x10x10 mm initial cube. Support both percentage along an edge and distance in mm from a clearly identified endpoint. Percentage is the default edge-position mode.
11. **Answered — scaling and angle adjustment.** Scaling is its own explicit operation. Editing the gem and adjusting/re-optimizing its cutting angles are separate operations. Do not couple a size change to automatic angle optimization, or treat a rough-dimension edit as implicit scaling of the whole finished gem. Uniform scaling preserves angles; any axis-specific geometric transform must be an explicit edit with its angle effects visible. Optical/material-driven optimization remains in the existing later milestone; this answer does not move an optimizer into M2.
12. **Answered — formulas.** Expressions/named formula parameters are not needed in M2. Implement geometric relationships first.
13. **Answered — imported relationships.** Import editable numeric cuts without guessing relationships the source file does not establish. Preserve asymmetric designs and explicit facet/index sets. Relationships explicitly present in a source may be retained if their meaning is supported and reported; otherwise let the user add relationships deliberately.
14. **Answered — off-tooth imports.** Open the design and report a mismatch with its stated gear. Preserve its authored geometry; suggest gears that can represent the facet directions on integer teeth. Let the user choose a suggested gear. If no compatible supported gear is found, ask how to adjust, if at all; leaving the import unchanged is permitted. Do not silently round positions, alter angles, invent symmetry or force a read-only conversion policy. Distinguish unresolved gear compatibility from invalid geometric meetpoint constraints. The user has not requested editable fractional-index controls.
15. **Answered — undo across sessions.** Save the design and persistent relationships. Undo/redo history remains session-only for M2.

## Engineering direction

These details can be developed without asking the user to choose algorithms or serialization internals:

- Preserve stable identities for tiers, individual facets and relationship targets. Do not bind a relationship merely to a current mesh vertex number or selection-list position.
- Store relationship intent, its parent references, endpoint orientation for edge positions, and which parameter is driven. Derived mesh coordinates alone are insufficient.
- Resolve targets against their defined construction stage. A later cut trimming away a visible feature must not by itself erase an earlier valid construction relationship. The question about missing targets concerns upstream changes at the referenced stage.
- Keep construction parameters, relationship records, derived planes and display geometry separate. Regenerate from the initial rough so shallower/removed cuts can restore material in the design.
- Maintain integer tooth indices throughout. Report overconstrained, underconstrained, cyclic, missing-reference and degenerate cases according to the policies selected above; never silently release links or change teeth.
- Keep invalid tier/relationship records available for repair or deletion. Preserve their identities and report why regeneration failed. A cached last-valid result, if shown, must be distinguished from the current invalid model.
- On parent deletion, try the preceding construction tier under answer 8. Keep other valid parents of a multi-parent relationship intact. Re-parent only when the replacement target is unambiguous and validates; otherwise retain invalid references for repair. Record the parent change visibly and make the deletion plus all re-parenting/status changes undoable together.
- Make user-selected angles the drivers during edits. Recompute depth and downstream target geometry while preserving those angles; invalid tiers require warnings and a user-resolved fallback, not an automatic change of cutting angle.
- Support multiple parent tiers in an acyclic dependency graph, including crown targets defined by pavilion/girdle features. Grouping or switching the view between pavilion and crown does not sever references.
- Represent explicit integer tooth sets and mirrored rotational patterns within a tier. A fivefold mirrored group is not interchangeable with ten uniformly spaced facets.
- Support explicit individual-facet independence under answer 4. Preserve stable facet identities/references when a facet is separated for asymmetric editing, and regenerate affected relationships rather than silently dropping them.
- Keep scaling, geometric editing and angle optimization as distinct commands. Uniform scaling should consistently scale physical dimensions, plane offsets and absolute-distance relationship values while retaining angles, tooth positions and relative edge percentages. Axis-specific transforms are explicit geometric edits, not an automatic optimization pass.
- Import source geometry and explicitly authored relationships only; do not infer dependencies from symmetry, coincident-looking meets or construction order. Asymmetric index lists remain explicit.
- Preserve off-tooth imported directions as source geometry with a gear-compatibility status, rather than quantizing them into the integer cutting model. Candidate gear suggestions must be checked against every affected direction and the source precision; distinguish exact supported matches from approximations. Never silently choose a replacement gear or apply rounding. Preserving unresolved source geometry does not expose fractional tooth options for authored cuts.
- Native persistence must retain unresolved import compatibility information and relationship definitions so reopening does not silently alter a design. Undo/redo stacks themselves are not saved.
- Keep numeric precision, tolerances and solver choice explicit engineering contracts. Retain the established higher-precision internal calculations; machine-angle display rounding must not silently change the authoritative design.
- Save relationship and parameter data in a versioned native format with atomic save/recovery behavior. Imported files receive a loss/unsupported-information report where necessary.
- Preview a parameter edit as a transaction, with one undoable application of the parameter and all resulting dependent changes/statuses. Invalid relationships stay invalid until repaired or deleted, per answer 7.

## Acceptance evidence to add before M2 review

1. Change an upstream tier angle/depth and demonstrate that dependent meets update, including multiple dependency levels.
2. Change rough proportions and verify relative/absolute target behavior under the selected policies.
3. Verify one-point and two-point constraints, valid integer symmetry, explicit individual-facet independence, and non-axis-aligned test designs.
4. Save/reopen and recover a design; edit the same driver afterward and verify the relationships still operate.
5. Remove/reorder/change a referenced feature and demonstrate the selected error/retargeting behavior; never bind to an unrelated nearby vertex.
6. Verify atomic undo/redo of a propagated edit, including restoration of relationship definitions and the regenerated solid.
7. Exercise contradictory constraints, missing references, degenerate points and cycles according to the agreed scope. A failed edit must not corrupt the last valid design.
8. Import representative asymmetric designs and verify no relationships are guessed. Exercise explicitly supported source relationships, missing/unsupported data reporting, compatible-gear suggestions and the user's choice to leave an off-tooth import unchanged. Confirm source geometry is not silently rounded or optimized.
9. Delete a parent with both re-parentable and non-re-parentable dependents; verify valid automatic re-parenting, explicit invalid statuses for failures, preserved unrelated parents, and complete undo/redo of the operation.
10. Verify separate scale/edit operations: uniform scaling preserves angles and relative positions while scaling absolute dimensions consistently; geometric angle edits trigger only the required relationship-driven depth changes, not an optimization pass.
11. Reopen a saved/recovered design: relationships still function, unresolved import statuses survive, and the new session starts without the prior undo/redo stack.

Delivery sequence within M2:

1. **M2.1 — parametric core and persistence:** physical rough/dimensions; stable tier/facet identities; persistent meetpoint relationships and angle-driven depth; dependency regeneration; visible invalid states; tier edits and independent facets; native save/load and recovery; session-only undo/redo. User-reviewable portable candidate.
2. **M2.2 — remaining editing workflow:** explicit scaling/transforms; construction order versus cutting instructions; metadata; dependency repair and deletion/re-parenting refinements; basic browser/preferences. Regression against the M2.1 relationship and persistence contracts.
3. **M2.3 — interchange and milestone audit:** GCS/GEM/ASC import, asymmetric source patterns, explicit source relationships, off-tooth compatibility and gear suggestions; complete M2 usage tests and a consolidated portable candidate.

This sequence orders the already agreed M2 scope. It does not defer agreed M2 features to a later milestone. Incremental builds do not constitute final M2 acceptance; the user passes or fails M2 against an identified consolidated build.

## Reference case — Gram Lone Star

The user supplied [Jeff R. Graham's Gram Lone Star](http://www.jewelcutter.com/graham/designs/gram_lone_star.shtml) to illustrate layered meetpoint construction. Its HTML cutting instructions were retrieved on 4 November 2026 over HTTP after the web browser fetch failed. Preserved source: `output/reference/gram_lone_star.html`. This is reference evidence, not an implemented import or a passing geometry fixture.

The page specifies an 80-position gear and fivefold mirror symmetry. Its dependency structure includes:

```mermaid
flowchart LR
    P1 --> P2["P2 — girdle"]
    P2 --> P3
    P3 --> P4
    P2 --> C1
    P2 --> C2
    C1 --> T["Table"]
    C2 --> T
```

This gives a useful M2 acceptance case: branched, cross-pavilion/crown relationships, a table with multiple parents, and mirrored nonuniform integer tooth sets. The listed angles are authored cutting inputs. Geometry reconstruction and exact feature references still need to be established and tested; cutting prose alone does not fully identify every persistent geometric anchor.

## M2.2 first implementation candidate — 0.2.0-m2.2.0

Implemented explicit uniform/axis scaling, whole-stone tooth rotation and proper 180-degree crown/pavilion flip, with reviewed previews and one-step undo. Stable transformed rough coordinates are now native authoring data. Nonuniform transforms separate tiers when angles/depths diverge, preserve supported links and complete parent-stage identities, and refuse unsupported/off-tooth results without rounding. Construction and instruction lists can be edited separately; instruction feasibility is checked against the actual cutting prefix. Metadata, tier notes, native browser previews, portable preferences and opt-in saved-baseline session restoration are available. Native writing advances to version 2; legacy version 1 reading remains supported.

This is an incremental M2.2 candidate, not final M2.2 or M2 acceptance. Per-side rotate/tangent-ratio controls, explicit nearest-tooth transform handling, dedicated girdle-thickness resizing and remaining metadata/preferences/source-workflow refinements remain tracked before the consolidated M2 audit. Whole-stone Z scaling must not be counted as dedicated girdle-thickness resizing.

## M2.3 first implementation candidate — 0.2.0-m2.3.0

Implemented GCS/GEM/ASC standard-layout decoding, source-plane/native-provenance preservation, default physical normalization with disclosure, explicit machine-gear compatibility and all-direction gear suggestions, reviewed integer conversion/nearest-tooth adjustment, browser/source opening and native save/recovery round trips. Imported patterns remain explicit and no meetpoint relationships are guessed. New native writes use version3; prior versions1/2 still read.

This candidate adds shape/suitability metadata, default-author/system-Open preferences, draft defaults and the source-safe float/encoding/recovery protections described in the build evidence. It is not final M2.3 or full M2 acceptance. Specialized M2.2 per-side transformations/girdle sizing and the remaining interchange/Datavue/full audit cases stay tracked. They were not silently removed from scope to introduce imports.
