# GemCraft architecture and dependency decisions

## M2.1.5 — Shift-drag event precedence and release tail

The depth slider uses explicit modifier transitions plus the live input state. Per-button/key snapshots cannot cancel authoritative fine mode. Each drag segment stores its sensitivity; mouse-up does not reinterpret a residual fine segment as a coarse delta when Shift was released first. Real motion after a modifier change continues at the requested sensitivity. A Fine active cue and opt-in modifier-only diagnostic expose detected state. Component failures and actual application regressions are documented in [Shift-drag regression](SHIFT_DRAG_REGRESSION.md). The full suite has 85 tests; exact user/native stream confirmation remains pending.

## M2.1.4 — optional girdle seam diagnosis

`symmetry.rs` measures sampled rotational seam deviations and searches bounded integer phase/unlinked-depth changes with angles fixed. `symmetry_ui.rs` runs it in a cancellable worker and exposes only explicit Run/Preview/Apply actions. Source stamps cover the native authoring state, revision, pending cut/relationships and requested check settings; stale results cannot be applied. Proposal previews do not replace source parameters. Applying is one source-snapshot undo step; pending cuts remain uncommitted. Checked geometry, excluded pending cuts and proposed geometry have separate labels and CUT guards. Analysis is neither an optical optimizer nor automatic symmetry enforcement. Full numerical/search contract: [girdle checker](GIRDLE_SYMMETRY_CHECK.md).

An undo-to-saved regression found during native verification is fixed: when the authoring revision returns to the saved state, its owned recovery snapshot is removed. An older recovered edit is no longer offered after a clean undo and relaunch. Existing recovery ownership locks remain intact. The full suite has 79 tests.

## M2.1.3 — visible depth slider

Build 0.2.0-m2.1.3 supersedes the separate Fine checkbox, narrow-range slider and depth-nudge row. The full-range slider and numeric field now sit outside the tier/angle scroll area and stay visible above CUT/APPLY at the baseline layout. The smaller mast heading leaves more room for ordinary controls.

`depth_slider.rs` draws a conventional track/handle. Normal click/drag maps across the rough's supported depth range. Shift+drag starts from the current value without snapping to the pointer, then moves by 0.0001 mm per UI point. Modifier transitions are processed in event order and stay relative. Unrounded drag accumulation preserves sub-step movement; displayed changes use four decimal places. Disabled/covered controls cannot start a drag, bounds clamp movement, and repeated layout passes do not replay input. Direct numeric entry and relationship-driven depth rules remain in place.

67 automated tests pass, including three component input tests and an actual headless UI Shift-drag from 5.0000 to 5.0020 mm. Baseline/ultrawide layout checks now assert the depth controls as well as CUT/APPLY. Native verification is recorded in the current M2 test report; the automation API does not support holding a modifier during its drag action, so Shift precision is verified through the application input route rather than claimed as a native automation check.

## M2.1.2 — lap-plane preview feedback

Build 0.2.0-m2.1.2 replaces the arrow-style cutting guides with one translucent, two-sided lap plane for the active tooth. `guides::cutting_plane` obtains the exact orientation from the cutting engine and positions the patch at `normal · point = depth`. It neither snaps to first contact nor clamps physical depths to the historical M1 range. The finite patch scales with the rough's display extent; the actual cut remains an infinite halfspace. Table/culet planes have no index direction.

The stone remains in design coordinates; the lap's orientation is shown relative to it. Symmetry partners remain part of the amber geometry preview, rather than displaying several simultaneous laps. The viewport toggle is now **Cutting plane**. Reference-stage picking suppresses the lap. Plane diagnostics replace the old runtime arrow-guide records; historical arrow tests/evidence remain identified by their build.

For valid preview geometry all retained vertices lie on one side of the lap. Its camera-facing normal determines drawing before or after the opaque stone, preserving the front/back relationship; the outline remains visible edge-on. An invalid draft that straddles the plane uses an overlay ordering approximation and keeps the existing invalid/partial-geometry warning. This shaded diagnostic display is not an optical renderer or a physical machine-motion simulation.

The feedback build has 63 passing automated tests. Four new plane tests cover agreement with actual preview facets, depth translation before contact/large dimensions, active integer tooth/table behavior and invalid parameters. A new headless UI test checks visibility before contact, updated index/angle/depth labeling, hiding the plane and no committed-document mutation. Current native verification is recorded separately in the M2 test report.

## M2.1 — 0.2.0-m2.1.1

The running application now uses `parametric::Document`. The earlier `document.rs` is retained as an M1 regression reference; it is not the application's current document model. `tests/parametric.rs` and the application workflow tests exercise the new path. The historical M1 decisions below retain their original context.

- `parametric.rs` stores authoritative physical rough dimensions, stable tier/facet IDs, explicit integer tooth lists, construction order, independent instruction order and meet targets. A vertex references three authored planes; an edge references two such vertices and an oriented percentage/mm position. References are resolved against their captured construction stage, never a transient mesh index or a nearest-feature guess.
- Geometry is normalized at **5 mm per model unit**. Initial dimensions are 10×10×10 mm. Native parameters serialize physical `depth_mm`; display rounding preserves untouched internal f64 values. Changing rough dimensions regenerates cuts rather than scaling authored offsets or absolute meet distances. View framing adapts to rough size independently of geometry.
- Regeneration proceeds in construction order, collecting immutable stage solids/plane registries. For each linked tier, depth is `normal · target` at the user's chosen angle/tooth. Two targets must agree to the meet tolerance; there is no automatic angle optimization. Failed tiers retain sources/errors and do not produce a stage. Explicit dependents become invalid when their captured stage cannot be evaluated. The displayed partial solid is labeled accordingly, including invalid draft edits.
- Uniform tooth rotations retain facet identities; explicit list edits retain IDs by tooth, allocating fresh IDs for replacements. Individual-facet separation preserves the facet ID and rotates supported reference identities to the separated facet's orientation. Missing/ambiguous rotated references cause an error before mutation. Parent deletion attempts references against the immediate construction predecessor; valid replacements are reported, failed attempts remain invalid.
- Edits regenerate a disposable candidate. Applying stores source parameters and all resulting statuses in one snapshot undo step. Invalid candidates can be retained for explicit repair. Undo/redo restores the complete authoring snapshot; it is never serialized. Restoring the allocator with its snapshot allows undo back to the saved byte-equivalent state; discarded redo branches cannot provide targets to new authoring records.
- `persistence.rs` implements GemCraft format version 1, JSON, units `mm`, 8 MiB load bound, structural validation and geometry regeneration. Invalid relationship records can round-trip. Unknown format versions/units and malformed identities are rejected before document replacement. This version has no interchange/off-tooth import representation yet; that is M2.3 work.
- Native saves write/sync a unique same-folder temporary file, preserve the prior file in `.gemcraft.bak`, then use Windows `ReplaceFileW` or `MoveFileExW`. Failed replacement never falls back to deleting the old design. These are ordinary local-filesystem guarantees; no universal power-loss or network-filesystem durability claim is made.
- `editing.rs` routes native dialogs, editing/picking, unsaved prompts and 30-second changed-document recovery. One OS file lock per portable folder prevents concurrent recovery writers. Another window can save native files but explicitly has no recovery in that folder. Recovery opens an unsaved copy with fresh session history. Broader session restoration/preferences remain M2.2.
- UI/viewport continue in Rust/egui. The controls scroll above a persistent CUT/APPLY region. Reference picking uses the same projection as drawing. Magenta targets/endpoints distinguish meets; reference-stage and partial-geometry banners identify what is shown.

Additional dependencies are pinned `rfd 0.17.2` for Windows-native file dialogs with default features disabled, and `windows-sys 0.61.2` for atomic file replacement. The locked graph builds offline using the cached registry. No network client, webview or runtime downloader was introduced. Dependency suitability/build checks are not an exhaustive security audit.

Meet tolerance is **1e-7 model units = 0.0000005 mm**. Vertex plane determinants below 1e-10 are rejected. Core clipping retains its existing epsilon/closure checks. These are numerical solver thresholds, not physical machine-accuracy claims. Native integer tooth groups support asymmetry; source import dialects, unsupported source relationships and gear compatibility remain for M2.3.

Current validation and native-interaction limitations: [M2 test report](M2_TEST_REPORT.md). Full M2 is not complete or accepted.

## Historical M1 architecture

Build: 0.1.0-m1.4. Target: Windows 11 x86_64-pc-windows-msvc.

## Layers

- `geometry.rs`: f64 cutting planes, closed convex polygon solid, clipping, cap construction, volume, manifold/winding/Euler validation. The starting block is a dimensionless [-1,1] cube. The positive side of each plane is removed.
- `document.rs`: committed cut groups and authoritative planes, disposable preview, atomic commit, snapshot undo/redo, gear state. History rebuilds geometry from validated plane records. Preview never mutates the committed design.
- `camera.rs`: orthographic orbit and zoom, separate from model state.
- `index_gear.rs`: engraved gear-rim control, fixed selection pointer and exact tooth readout; ordered pointer events preserve drag direction, whole-tooth snapping and cyclic wrapping, including batched input.
- `guides.rs`: display-only cut targets derived from authoritative plane normals. Targets are the centroid of a pending facet when present, otherwise the first-contact support feature. Guides never modify the solid.
- `viewport.rs`: immutable solid/camera display; CPU projection of visible convex polygons, shaded GPU rasterization via egui/wgpu, optional outlines and hidden edges.
- `app.rs`: Rust immediate-mode UI, numeric validation, command routing, local dialogs, portable-directory probe and opt-in local diagnostics.
- `main.rs`: native window and wgpu startup; embedded icon and default fonts, no external assets required.

## Dependencies

Selected eframe/egui 0.36.2 with the wgpu renderer and embedded default fonts, plus serde/serde_json for diagnostic records. Cargo.lock records exact transitive versions, including wgpu 30.0.1. This choice provides a native Rust window/UI, local text controls, and access to the graphics device for a later separate optical renderer. Default eframe features are disabled; only fonts and wgpu are requested. No webview, service, analytics, updater, registration or application network client is used.

This is an M1 dependency review for suitability and actual build/runtime behavior, not an exhaustive security audit of every transitive dependency. The release package includes registry-provided dependency license notices. Crate registries and a build toolchain are development requirements, not runtime requirements.

The MSVC target uses `+crt-static`. Runtime graphics drivers and Windows system DLLs remain platform dependencies. Vulkan was selected on the test RTX 5090. Do not equate GPU presentation with hardware ray tracing: M1 does not implement optical tracing. M3 should use a dedicated GPU renderer consuming immutable geometry/material/lighting snapshots, with independent accuracy and performance tests.

## Deliberate workflow changes

- A live amber pending preview and explicit CUT separate proposed and committed geometry.
- A modern toolbar exposes M1 actions directly; source menus with deferred actions are not empty placeholders.
- Indices are u32 physical teeth in the authoritative domain, UI and derived guides. Equally spaced symmetry must divide the gear count. Table/culet cuts have no index direction.
- Changing gears preserves existing tiers' original gear, integer indices and plane geometry. Pending orientation snaps to the nearest new tooth, with incompatible symmetry reset to 1; the dialog previews these changes.
- Angles have 0.01° buttons with f64 internal calculations.
- The gear rim and direct entry accept integer teeth. Dragging the rim right brings lower-numbered teeth under the fixed pointer; dragging left brings higher-numbered teeth. Clicking a tick centers it. Direction guides show the main index and symmetry partners before contact and on pending facets. Far-side targets are explicitly labeled.
- Incompatible symmetry highlights the field, explains the between-teeth spacing and lists valid counts. CUT remains disabled until the input is valid.
- Fine depth uses a local ±0.01 slider range and 0.0001 nudges; coarse depth spans the full allowed range.
- New cube and close confirm loss of committed M1 cuts. Pending preview reset is a separate action.
- Read-only portable locations produce an explicit session-only state; `GEMCRAFT_DATA_DIR` is an opt-in alternative.

## Numerical contract

Planes are normalized. The geometric epsilon is 1e-9 in model coordinates; vertex matching uses 8e-9. Cut results below 1e-9 volume, or removal at or below 1e-9 volume, are rejected. Convexity follows from intersecting halfspaces. Final preview results must have outward face winding, each edge shared twice in opposite directions, and Euler characteristic 2. Analytical-volume tests and independent reconstruction checks supplement topology validation.

The UI bounds symmetry to 360 and cut groups to 256. Highly complex or nearly degenerate designs may be rejected or slow; these limits are not the later optical renderer's benchmark envelope. Asymmetric edits, meetpoints, tier regeneration, physical units and persistence need additional domain contracts in M2.

## M2.2 document operations and portable workspace

`operations.rs` constructs review candidates from authoritative authoring data. Affine plane transforms use the inverse transpose for normals and the reciprocal normal length for offsets. The rough stores unit-length basis columns plus local millimeter edge lengths, supporting rotated and oblique stock without moving stable rough-face identities. Positive axis scaling and proper rotations preserve handedness. Rough regeneration transforms both vertices and normals; bounds, volume and view framing use the transformed stock.

Facets sharing an angle/depth remain grouped. A nonuniform transform that separates those values uses the explicit independence operation, then maps captured stages to the end of each expanded original group. Absolute edge distances scale by the transformed edge length; percentages remain relative. Gear directions are checked before candidate installation; off-tooth directions are refused without quantization. Failed reference transfers produce errors rather than inferred constraints. The original document is unchanged until Apply, guarded by a native source snapshot; installation is one undo transaction.

`parametric.rs` keeps construction order separate from instruction order. Instruction diagnostics replay planes and check target existence against each actual cutting prefix, without altering authoritative construction. Native version 2 stores the rough frame, information, notes and instruction convention; version 1 defaults the new fields. Unsupported versions remain rejected.

`workspace_data.rs` validates portable preferences and clean-session snapshots and performs bounded nonrecursive native-file listings. `workspace.rs` owns the UI, background folder/preview receivers and reviewed transform state. Only explicit preference/recent changes write preferences. Clean-session restore is opt-in and requires the existing recovery owner lock; crash recovery takes priority. Close snapshots use the saved baseline, so Discard cannot resurrect changes. If the source file changed externally, restore is an unsaved copy without its old overwrite path. No network client or profile fallback was added.

## M2.3 source-preserving interchange

`interchange.rs` decodes standard GCS XML1000, GemCad ASC and GEM layouts into source-plane records, explicit facets, metadata and warnings. Format limits are covered by the fixtures in `tests/fixtures/interchange`. GCS surface offsets come from polygon geometry rather than its stored mast-depth parameter. ASC signed gears/reference offsets and GEM's source coordinate conversion are applied before machine compatibility is considered. Guide records are distinct from cutting geometry. No persistent relationships are inferred.

`imports.rs` builds a bounded convex solid from source planes, checks available vertices against it, scales initial X width to10mm (source units unspecified) and verifies regeneration against the interpreted geometry. The original source origin is preserved. Source files are capped at2MiB and the mapper at1,024cutting facets/256tiers/360facets per tier; unsupported/open/invalid geometry produces an error instead of guessed rough boundaries. Original bytes are stored as bounded hex provenance with reported unsupported fields. This preserves information without claiming that source optics, preform/guide/styling or every format variant is implemented.

Native version3 adds `Facet.source` unit normals/per-facet depth in mm and `Authoring.imported` provenance. Source planes take precedence over integer authoring placeholders and are never treated as editable fractional teeth. Source-direction lists are labeled in the UI; integer edits, independence and repair suggestions require explicit conversion. Uniform scaling can retain source planes without conversion. Metadata now includes optional suitability ranges. Readers accept native1/2/3; old applications reject version3. Clean-session snapshots write version2 (read1/2), preventing older versions from ignoring source-plane overrides. JSON uses the float_roundtrip feature to retain source f64 values across save/reopen. Native decode verifies that canonical output fits the8MiB writer bound.

Compatibility derives azimuth from each actual normal, not source index labels. It checks only the shared source-derived standard gear catalog (32,64,72,77,80,84,88,96,120,360), capped at360, at1e-7degrees azimuth tolerance; suggestions test every direction. Larger/nonstandard source or legacy geometry counts remain data, not selectable authoring gears. Horizontal table/culet indices are irrelevant. Explicit conversion preserves facet IDs, separately groups differing angles/depths or duplicate teeth and maps captured source-stage references to the complete expanded group. Existing authored tiers keep their gears/links. Nearest-tooth approximation is an explicit reviewed opt-in with angular and volume changes; unresolved/invalid records are retained until repair/deletion. The original source bytes remain provenance after conversion.

`imports_ui.rs` keeps loading, source review and conversion candidates separate from the current document. Parsing/browser preview runs in workers; Cancel, stale-state guards and the ordinary dirty-document prompt prevent accidental replacement. Source opening creates an unsaved native copy with fresh history, preserving the recovery-owner lock and clearing obsolete owned recovery only after acceptance. Applied conversions are one undo step. Native Save refuses source-format destinations. Encoding failures remain dirty and cannot overwrite a usable recovery snapshot.

Portable preferences add default author for new documents, Windows-versus-browser Open and draft Restore defaults preserving recents. Shape/suitability editing is document metadata rather than an optical-material selection. Source imports never infer author/date from ASC/GEM headings.

## Index subdivisions and standard gear policy

`gears.rs` is the shared authoring/review catalog from source UI evidence:32,64,72,77,80,84,88,96,120,360. New authoring/default/conversion validation and all gear selectors use it. Suggestions filter only that catalog; larger/nonstandard source declarations stay source data with warnings. Generic geometric decoding retains legacy count support so existing planes are not silently changed.

`index_marks.rs` derives read-only cut/quarter/half/three-quarter angular marks from actual plane normals of the last valid multi-direction construction tier. It sorts/deduplicates azimuths and subdivides each adjacent cyclic gap, preserving uneven patterns and using the active gear only to determine actual whole-tooth availability. Table/culet and failed tiers are skipped; instruction order has no effect. Both `index_gear.rs` and the Crown/Pavilion renderer use the same marks. These are visualization data, never authoring fractions or inferred persistent meets.

The rim's input hit handling selects a marker's explicit integer tooth, blocks between-tooth guide clicks and retains ordinary integer dragging from either position. Quarter/half marks have a separate band beneath the tooth engraving. Top views show a full numbered ring with the same colored guides; crowded patterns reduce labels. Guide visibility and reference data are included in opt-in diagnostics. Five domain tests, two application pointer/render tests and a rim-drag regression cover the behavior.
## M3.1 optical rendering addition — 6 November 2026

M3.3 adds `tilt.rs` for diagnostic definitions/sampling, `tilt_gpu.rs` and appended `tilt.wgsl` for GPU metrics/images, and `tilt_ui.rs` for cancellable snapshot-based sweeps and plots. Normal optical targets retain their 16-byte accumulation stride; analysis targets use 48 bytes for four metrics, hit/table/residual metadata and shader-encoded preview color. Reserved uniform components carry table height and observer-cone threshold only for analysis. A worker reads back diagnostic data for numerical reduction; the studio renderer's texture publication remains unchanged. Exact definitions and bounds: docs/M3_TILT_PERFORMANCE.md.

M3.2 adds `light_path.rs`, a bounded f64 diagnostic tracer which records real facet indices, surface points, directions, Fresnel weights and power budgets without modifying document geometry. `light_path_ui.rs` provides an independent wireframe camera and session-only ray seeds, Fire/point/Ctrl-click input, interaction selection and a critical-angle cone. Geometry changes clear rays; RI/color/interface-limit changes retrace seeds. No image-renderer CPU fallback is introduced. Analytical energy, Snell/TIR and the production GPU slab probe cross-check the diagnostic model. Details: docs/M3_LIGHT_PATH_VIEWER.md.

M3.1.5 replaces random Fresnel branch selection with deterministic weighted escape-lobe summation, exploiting the single convex homogeneous body: outside entry reflection escapes, internal transmission escapes, and one internal reflection continues. No throughput threshold is used; the configured interface limit is unchanged. Halton subpixel samples handle antialiasing; sample zero is the pixel center. Alpha in the accumulation buffer records the maximum remaining RGB throughput rather than a stochastic truncation indicator. The shader is checked against an independent parallel-slab energy series and the frozen M3.1.4 grain baseline. The latter is test-only and is not bundled into the application.

`GpuPreview` now separates the compute work target from a completed display texture. After a queue-completion callback, the next UI update queues a GPU texture copy and records the scene key/sample count being published. The egui texture ID stays valid throughout camera/settings/resolution changes, displaying the previous completed image until the replacement is ready. Only one compute job is in flight; busy input is coalesced rather than resetting live target metadata. A new scene starts with one AA ray even when stationary batches are larger. Submitted/completed samples and held/published frame counts are distinct in opt-in diagnostics. No CPU readback is used for presentation.

M3.1.4 adds a projected stage footprint to the fixed backplate. Rust derives a stage below the normalized stone bounds, projects the beam center and ellipse axes into the camera frame, and uploads the inverse covariance and light-scaled power. This scene-constant math runs once per snapshot, not per traced ray. WGSL samples the Gaussian using each escaped ray's intersection with the camera-aligned backplate at eye depth -4. Incidence bounds grazing spread; a small covariance blur handles edge-on views. The uniform block is now 160 bytes; existing optical/batch field offsets are unchanged. No clipping planes or document geometry change. The expanded viewport uses its full area; only the dock renders the shared settings footer.

M3.1.2 removes variable source radius/exposure from `OpticalSettings`. Uniform layout remains stable: the source radius is a fixed constant and the display multiplier is 1.0. `stone_color_srgb` replaces user-entered absorption coefficients; `absorption_per_mm()` converts sRGB transmission through a fixed 10 mm reference path to Beer–Lambert coefficients. Named materials update only the scalar RI; custom numeric edits clear the UI preset label. The material table includes primary-source URLs and is compiled into the offline app. Neither material/color nor light controls change document geometry, metadata or history. Settings buttons use a font-independent vector gear below each render view.

Feedback build M3.1.1 docks the renderer below the cut sequence and uses one shared render texture for the dock/expanded viewport, avoiding duplicate GPU jobs. The foreground settings window is hidden while a document modal is active. Orbit input filters new presses by their actual UI layer, so dragging the render does not rotate the cutting camera. The dock and expanded viewport share an optical camera independent of the cutting camera.

`RenderQuality` controls resolution, target samples and batch size independently of optical path depth. WGSL evaluates 1–32 independent samples per invocation and updates the running linear mean once per batch; `dispatch` remains a one-sample reference route. Quality target/batch changes resume existing accumulation, whereas geometry/camera/settings/image-size changes invalidate it. `controls.rs` wraps egui Buttons with an outer shadow and bevel edges without replacing their interaction contract.

`optics.rs` supplies render-only inputs and f64 reference math. `optical_gpu.rs` uploads normalized convex planes and physical scale to WGSL compute (`optical.wgsl`). Each invocation sums weighted escaping light along the internal path, including Snell transmission, TIR and Beer–Lambert absorption; linear RGB subpixel means accumulate in a storage buffer. The output applies a fixed display multiplier, Reinhard tone mapping and sRGB encoding before egui presentation. Camera paths start/end in air, so transmission eta-squared factors cancel across a complete path.

The renderer has one compute submission in flight, bounded allocations and complete scene/camera/settings/size keys. Changed scenes preserve the last completed image; sample zero overwrites work accumulation once the new snapshot can be submitted. Texture replacement reuses the egui texture ID, and Drop releases it. Rendering never mutates the f64 document. Invalid documents are refused in Optical view rather than presenting partial geometry as a complete gemstone. Optical settings are session-only, separate from native document metadata.

The first increment is isotropic, ideal polish and RGB with a visible finite interface limit; no spectral dispersion or measured mineral claim. `tests/optical_gpu.rs` is an explicit hardware verification test, ignored in the ordinary platform-independent suite. It exercises the production pipeline, numerical probes, egui texture registration/reset and both display-size images. Timings include upload/submission/wait and exclude native UI/display. See docs/M3_OPTICAL_PREVIEW.md.

# M3.4 Manual Optimizer

`optimizer.rs` generates exact tangent-ratio candidates for finished level-rim girdles, preserving original rough dimensions and transferable authored meets. `optimizer_gpu.rs` creates bounded face-up images with the production optical shader; `optimizer_ui.rs` isolates local evaluation settings and cancellable workers, with source stamps checked before selection/Apply. Candidate Preview reuses its own `OpticalView`; Graph embeds a separate `TiltView` with copied preferences. Diagnostic GPU rotation has its own pipeline/scene key; the main renderer retains its studio default. Apply installs a reviewed authoring candidate in one undo step. See [model and limits](M3_MANUAL_OPTIMIZER.md).

# M3.5 Size / Yield Calculator

`size_yield.rs` computes axis-aligned dimensions, optional level-rim component/table measurements, fixed-shape ratios and invertible SG/carat estimates. Its calculator owns a hypothetical uniform scale and independent SG; it holds no document mutation path. `size_yield_ui.rs` stamps committed authoring, retains session assumptions and refreshes measurements on source changes. Invalid or unavailable quantities are explicit. `offscreen_ui.rs` is an opt-in production UI GPU-rendering test at both target sizes, requiring no native window or desktop input. See [definitions and limits](M3_SIZE_YIELD.md).

# M3.6 Cutting Assistant

`cutting_assistant.rs` reads committed planes in instruction order, caches completed-tier solids and clips partial-tier prefixes. Its cursor distinguishes initial rough, individual facet, completed tier and finished boundary. Temporary per-placement tags drive shaded highlighting without modifying authored identities. `cutting_assistant_ui.rs` owns an isolated camera and source-stamped drag payloads; the app uses the existing atomic instruction reorder and rejects stale/active-edit requests. Checkpoints reset on authoring changes. Native/desktop verification remains separate from the expanded four-image production offscreen UI test. See [transport and state rules](M3_CUTTING_ASSISTANT.md).

# M4.1 Surface exports

`exports.rs` builds immutable GEM/ASC/OBJ/STL/DXF artifacts from the committed closed surface, including explicit loss/units reports. Faceting outputs group surviving planes by instruction order; mesh outputs use design axes/mm and outward faces. Unsupported ASC directions/depths are refused. `exports_ui.rs` separates review, destination/type validation and explicit replacement from native Save, using the existing atomic output/backups. A standalone Python reader checks 19 generated fixtures independently; offscreen app tests cover the export panel at both target layouts without desktop input. See [formats and interoperability limits](M4_EXPORTS.md).

