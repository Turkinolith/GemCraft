# M3.6 Cutting Assistant — 0.3.0-m3.6.0

Tools > Cutting Assistant plays the saved instruction sequence using the committed design's fixed cut planes. It is independent of pending cuts and the main editing/render cameras. Its shaded proof view supports drag orbit, wheel zoom and double-click reset. The active placement is amber when visible. Completing a tier highlights its visible surviving facets. Begin/End have no active header or highlighted row. No dop or machine model is drawn, consistent with the gemstone-only scope.

## Transport semantics

The source establishes Begin, a current facet, a completed current tier, and an End beyond the last tier. Exact transport event assignments were unresolved; these are explicit GemCraft rules:

| Action | Result |
|---|---|
| Begin | Original physical rough, zero placements. |
| Next Facet | Next authored facet in the current tier, then first facet of the next tier. After the final facet, a further click enters End. From a completed-tier selection, advance to the next tier's first facet. |
| Prev. Facet | Remove one placement. From a completed tier, return to its penultimate facet; a single-facet tier returns to the preceding tier's last facet or Begin. From End, first return to the final facet at full geometry, then continue backward. |
| Next Tier | Complete the current incomplete tier. If already complete, complete the next tier. From Begin complete the first tier; beyond the last enter End. |
| Prev. Tier | Complete the preceding tier, or Begin for the first tier. From End return to the last completed tier. |
| Click row | Complete that tier and all preceding instruction rows. |
| End | Apply all saved placements, show the finished stone, clear the active header/row. |

Backward buttons are disabled at Begin, forward buttons at End, and all transport buttons for an empty design. Empty valid rough remains viewable. Invalid construction tiers block playback with an explanation. Up to 4096 authored placements are supported in this increment. Horizontal table/culet planes count as a single placement and show **Any index**, without pretending to require a gear tooth. Integer teeth honor the document's reversed instruction-numbering preference. Imported arbitrary directions remain exact and show **Source azimuth** in degrees; no physical fractional tooth is introduced. Angles are derived from actual plane normals and honor the angle-display preference. Completed tiers with differing source angles show Mixed source angles.

## Geometry and sequence warnings

Initial rough retains actual dimensions and its authored orientation frame. Each facet clips the rough with its committed f64 plane, in `instruction_order` and the tier's explicit stored facet order. Meetpoint depths are already resolved in construction order; playback does not recalculate or guess relationships against a different temporary solid. Tier checkpoints are cached; a partial tier applies only its prefix to its checkpoint. Highlight tags exist only in the disposable display solid. End matches committed volume and vertex positions within floating-point tolerance.

The existing instruction validator reports required construction stages that have not been cut, unavailable meet features and tiers that remove no material in that sequence. These appear under Sequence warnings. A no-op current placement is also called out. Warnings do not reorder tiers, adjust angles/depths or delete links. Proof geometry shows the authored halfspaces even when a meetpoint-dependent physical cutting order is unsuitable. No abrasion, machine motion or manufacturing tolerances are simulated.

## Reordering and state

Drag a row's **Drag** handle onto the upper/lower half of another row to insert before/after it. A visible line marks the insertion side. This changes saved instruction order immediately in one undo step and marks the document dirty; construction order, facets, geometry and relationships remain unchanged. The pending cut is preserved by the reorder action. Native Save retains the new order. Close does not roll it back. Undo/Redo uses the workspace's existing history behavior, including its normal pending-preview reset when invoked through the main UI.

Reordering is blocked during active tier edits and meetpoint picks. The drag payload records its source authoring snapshot; changed source data rejects stale drops. Drops onto the same position create no undo entry. Changes to committed authoring or instruction order discard cached playback and return to Begin, retaining the separate viewing camera. Closing/reopening the same source retains session playback. Progress, camera and caches are not serialized. Scroll long lists before choosing distant targets; drag-edge autoscrolling is not provided in this increment.

## Implementation and verification

`cutting_assistant.rs` owns the state machine, cached prefix geometry, exact direction labels and pure row moves. `Document::initial_rough` exposes a read-only physical rough reconstruction. `cutting_assistant_ui.rs` owns preview/camera, real transport controls, warnings, row selection and typed drag payloads. The app validates reorder stamps and applies the existing atomic instruction-order operation.

Five domain tests cover every forward/reverse facet, tier boundaries and empty/single-horizontal designs, no-op cuts, independently clipped geometry, final vertices, saved ordering/meet warnings, oriented rough, reversed labels, source directions and invalid construction. State tests cover source refresh and invalid-source clearing. Full-app simulated input tests at 1264×680 and 5120×1440 exercise navigation, row selection, orbit/zoom, drag/drop, Save encoding, one-step Undo/Redo, stale payload rejection and active-edit guards. They check authoring, relationships, pending fields, cameras, render settings and history independence as appropriate.

The GPU test renders both Cutting Assistant and Size/Yield through the production app to offscreen textures at both sizes. All four images are retained; the assistant images are visually inspected. Tests open no native window, inject no desktop input and capture no desktop. Native startup/input/DPI and displayed FPS remain pending at the user's request. Optical/tilt/optimizer hardware regressions also run offscreen. See M3_6_0_TEST_REPORT.json for exact build evidence. Full M3 acceptance and earlier geometry/measurement gaps remain open.
