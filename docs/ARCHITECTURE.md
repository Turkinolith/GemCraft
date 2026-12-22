# GemCraft architecture and dependency decisions

GemCraft is a Rust application built on eframe/egui with the wgpu renderer. Design geometry is computed in f64 on the CPU; optical rendering and diagnostics run as WGSL compute shaders on the GPU. Target platforms are Windows 11 (x86_64-pc-windows-msvc), macOS and Linux.

## Geometry core

- `geometry.rs`: f64 cutting planes, closed convex polygon solid, clipping, cap construction, volume and manifold/winding/Euler validation. The positive side of each plane is removed.
- `camera.rs`: orthographic orbit and zoom, separate from model state.
- `viewport.rs`: immutable solid/camera display; CPU projection of visible convex polygons, shaded GPU rasterization via egui/wgpu, optional outlines and hidden edges.
- `guides.rs`: display-only guides derived from authoritative plane normals. `guides::cutting_plane` obtains the exact lap orientation from the cutting engine and positions a translucent, two-sided patch at `normal · point = depth` for the active tooth. The finite patch scales with the rough's display extent; the actual cut remains an infinite halfspace. Table and culet planes have no index direction. For valid preview geometry all retained vertices lie on one side of the lap, and its camera-facing normal decides whether it is drawn before or after the opaque stone. Guides never modify the solid.

### Numerical contract

Planes are normalized. The geometric epsilon is 1e-9 in model coordinates; vertex matching uses 8e-9. Cut results below 1e-9 volume, or removal at or below 1e-9 volume, are rejected. Convexity follows from intersecting halfspaces. Results must have outward face winding, each edge shared twice in opposite directions, and Euler characteristic 2. Analytical-volume tests and independent reconstruction checks supplement topology validation.

Meet tolerance is **1e-7 model units = 0.0000005 mm**. Vertex plane determinants below 1e-10 are rejected. These are numerical solver thresholds, not physical machine-accuracy claims. Symmetry is bounded to 360. Highly complex or nearly degenerate designs may be rejected or slow.

## Parametric document

`parametric::Document` is the application's document model.

- `parametric.rs` stores authoritative physical rough dimensions, stable tier/facet IDs, explicit integer tooth lists, construction order, independent instruction order and meet targets. A vertex references three authored planes; an edge references two such vertices and an oriented percentage/mm position. References are resolved against their captured construction stage, never a transient mesh index or a nearest-feature guess.
- Geometry is normalized at **5 mm per model unit**. Native parameters serialize physical `depth_mm`; display rounding preserves untouched internal f64 values. Changing rough dimensions regenerates cuts rather than scaling authored offsets or absolute meet distances. View framing adapts to rough size independently of geometry.
- Regeneration proceeds in construction order, collecting immutable stage solids and plane registries. For each linked tier, depth is `normal · target` at the user's chosen angle and tooth. Two targets must agree to the meet tolerance; there is no automatic angle optimization. Failed tiers retain sources and errors and do not produce a stage. Explicit dependents become invalid when their captured stage cannot be evaluated, and the displayed partial solid is labeled accordingly.
- Uniform tooth rotations retain facet identities; explicit list edits retain IDs by tooth, allocating fresh IDs for replacements. Individual-facet separation preserves the facet ID and rotates supported reference identities to the separated facet's orientation. Missing or ambiguous rotated references cause an error before mutation. Parent deletion attempts references against the immediate construction predecessor; valid replacements are reported, failed attempts remain invalid.
- Edits regenerate a disposable candidate. Applying stores source parameters and all resulting statuses in one snapshot undo step. Invalid candidates can be retained for explicit repair. Undo/redo restores the complete authoring snapshot and is never serialized. Restoring the allocator with its snapshot allows undo back to the saved byte-equivalent state.
- Construction order is separate from instruction order. Instruction diagnostics replay planes and check target existence against each actual cutting prefix without altering construction.

## Persistence, editing and workspace

- `persistence.rs` implements the versioned `.gemcraft` JSON format (units `mm`, 8 MiB load bound, structural validation and geometry regeneration). Readers accept versions 1–6; unknown versions, units and malformed identities are rejected before the document is replaced. JSON uses the float_roundtrip feature to keep f64 values exact across save and reopen. Native decode verifies that canonical output fits the 8 MiB writer bound.
- Native saves write and sync a unique same-folder temporary file, preserve the prior file as `.gemcraft.bak`, then use Windows `ReplaceFileW` or `MoveFileExW` (or the platform equivalent). Failed replacement never falls back to deleting the old design. These are ordinary local-filesystem guarantees, not a power-loss or network-filesystem durability claim.
- `editing.rs` routes native dialogs, editing and picking, unsaved prompts and 30-second changed-document recovery. One OS file lock per data folder prevents concurrent recovery writers. Recovery opens an unsaved copy with fresh session history; when the authoring revision returns to the saved state, its owned recovery snapshot is removed.
- `workspace_data.rs` validates preferences and clean-session snapshots and performs bounded nonrecursive native-file listings. `workspace.rs` owns the UI, background folder/preview receivers and reviewed transform state. Clean-session restore is opt-in and requires the recovery owner lock; crash recovery takes priority. If the source file changed externally, restore is an unsaved copy without its old overwrite path.
- `depth_slider.rs` draws the depth track and handle. Normal drag maps across the rough's supported depth range; Shift+drag moves relative to the current value by 0.0001 mm per UI point. Modifier transitions are processed in event order, each drag segment keeps its own sensitivity, and unrounded accumulation preserves sub-step movement.

## Document operations

`operations.rs` builds review candidates from authoritative authoring data. Affine plane transforms use the inverse transpose for normals and the reciprocal normal length for offsets. The rough stores unit-length basis columns plus local millimeter edge lengths, supporting rotated and oblique stock without moving stable rough-face identities. Positive axis scaling and proper rotations preserve handedness.

Facets sharing an angle and depth remain grouped. A nonuniform transform that separates those values uses the explicit independence operation, then maps captured stages to the end of each expanded group. Absolute edge distances scale by the transformed edge length; percentages remain relative. Off-tooth directions are refused without quantization. Failed reference transfers produce errors rather than inferred constraints. The original document is unchanged until Apply, which is one undo transaction.

`symmetry.rs` measures sampled rotational seam deviations and searches bounded integer phase and unlinked-depth changes with angles fixed; `symmetry_ui.rs` runs it in a cancellable worker with explicit Run/Preview/Apply. Source stamps cover the authoring state, revision, pending cut and requested settings, so stale results cannot be applied. See [girdle checker](GIRDLE_SYMMETRY_CHECK.md).

`proportions.rs` implements girdle resizing and crown/pavilion tangent-ratio edits; see [proportion editing](PROPORTION_EDITING.md).

## Interchange and imports

`interchange.rs` decodes GCS XML1000, GemCad ASC and GEM layouts into source-plane records, explicit facets, metadata and warnings. Format limits are covered by the fixtures in `tests/fixtures/interchange`. GCS surface offsets come from polygon geometry rather than its stored mast-depth parameter. ASC signed gears and reference offsets, and GEM's coordinate conversion, are applied before machine compatibility is considered. No persistent relationships are inferred.

`imports.rs` builds a bounded convex solid from source planes, checks available vertices against it, scales the initial X width to 10 mm (source units are unspecified) and verifies regeneration against the interpreted geometry. Source files are capped at 2 MiB and the mapper at 1,024 cutting facets, 256 tiers and 360 facets per tier; unsupported, open or invalid geometry produces an error instead of guessed rough boundaries. Original bytes are stored as bounded provenance with reported unsupported fields.

Imported facets keep source unit normals and per-facet depths in millimeters. Source planes take precedence over integer authoring placeholders and are never treated as editable fractional teeth. Integer edits, independence and repair suggestions require explicit conversion. Compatibility derives azimuth from each actual normal, not source index labels, and checks the standard gear catalog at 1e-7 degrees. Explicit conversion preserves facet IDs, groups differing angles, depths or duplicate teeth separately and maps captured source-stage references to the complete expanded group. Nearest-tooth approximation is an explicit reviewed opt-in that reports angular and volume changes.

`imports_ui.rs` keeps loading, source review and conversion candidates separate from the current document. Parsing and preview run in workers; Cancel, stale-state guards and the dirty-document prompt prevent accidental replacement. Opening a source file creates an unsaved native copy with fresh history. Native Save refuses source-format destinations.

## Index gear and subdivisions

`gears.rs` is the shared standard gear catalog (32, 64, 72, 77, 80, 84, 88, 96, 120, 360) used by authoring, conversion validation and all gear selectors. Larger or nonstandard source declarations stay source data with warnings.

`index_gear.rs` draws the engraved gear rim with a fixed selection pointer; ordered pointer events preserve drag direction, whole-tooth snapping and cyclic wrapping. `index_marks.rs` derives read-only quarter, half and three-quarter marks from the actual plane normals of the last valid multi-direction construction tier, subdividing each adjacent cyclic gap and using the active gear only to decide whole-tooth availability. The rim and the crown/pavilion top view share these marks. They are visualization data, never authoring fractions or inferred meets.

## Optical rendering

`optics.rs` supplies render-only inputs and f64 reference math. `optical_gpu.rs` uploads normalized convex planes and physical scale to WGSL compute (`optical.wgsl`). Each invocation sums weighted escaping light along the internal path, including Snell transmission, total internal reflection and Beer–Lambert absorption. Because the convex homogeneous body has one continuing internal branch per interface, outside reflection and internal transmission escape and one internal reflection continues; no throughput threshold is used and the configured interface limit is fixed. Halton subpixel samples handle antialiasing, with sample zero at the pixel center. The accumulation buffer's alpha records the maximum remaining RGB throughput. On GPUs with ray-tracing hardware, stones with 8 or more facets are traced through a hardware acceleration structure; the per-facet intersection loop remains the fallback and gives the same result. Output applies a fixed display multiplier, Reinhard tone mapping and sRGB encoding. Camera paths start and end in air, so transmission eta-squared factors cancel.

`GpuPreview` separates the compute work target from a completed display texture. After queue completion, the next UI update copies the result on the GPU and records the published scene key and sample count. The egui texture ID stays valid through camera, settings and resolution changes. One compute job is in flight; busy input is coalesced. A new scene starts with one antialiasing ray even when stationary batches are larger. No CPU readback is used for presentation.

`RenderQuality` controls resolution, target samples and batch size independently of optical path depth. WGSL evaluates 1–32 samples per invocation and updates the running mean once per batch. Target and batch changes resume accumulation; geometry, camera, settings and image-size changes invalidate it.

The stage footprint is computed once per snapshot: Rust derives a stage below the normalized stone bounds, projects the beam center and ellipse axes into the camera frame and uploads the inverse covariance and light-scaled power. WGSL samples the Gaussian at each escaped ray's intersection with the camera-aligned backplate. `stone_color_srgb` converts sRGB transmission through a fixed 10 mm reference path into Beer–Lambert coefficients. `dispersion.rs` adds the RGB-band wavelength model; see [dispersion rendering](DISPERSION_RENDERING.md).

Rendering never mutates the f64 document. Invalid documents are refused rather than shown as a complete gemstone. Optical settings are separate from document geometry and history. `tests/optical_gpu.rs` is an explicit hardware verification test, ignored in the ordinary platform-independent suite. See [optical preview](OPTICAL_PREVIEW.md).

`controls.rs` wraps egui buttons with an outer shadow and bevel edges without changing their interaction contract. `light_gizmo.rs` draws the background light guide.

## Diagnostics and analysis

- **Tilt Performance:** `tilt.rs` holds diagnostic definitions and sampling, `tilt_gpu.rs` and `tilt.wgsl` compute GPU metrics and images, and `tilt_ui.rs` runs cancellable snapshot-based sweeps and plots. Normal optical targets keep a 16-byte accumulation stride; analysis targets use 48 bytes for four metrics, hit/table/residual metadata and shader-encoded preview color. A worker reads back diagnostic data for numerical reduction. See [tilt performance](TILT_PERFORMANCE.md).
- **Light Path Viewer:** `light_path.rs` is a bounded f64 diagnostic tracer that records real facet indices, surface points, directions, Fresnel weights and power budgets without modifying geometry. `light_path_ui.rs` provides an independent wireframe camera, session-only ray seeds and a critical-angle cone. Geometry changes clear rays; RI, color and interface-limit changes retrace seeds. See [light path viewer](LIGHT_PATH_VIEWER.md).
- **Manual Optimizer:** `optimizer.rs` generates exact tangent-ratio candidates for finished level-rim girdles, preserving original rough dimensions and transferable meets. `optimizer_gpu.rs` creates bounded face-up images with the production shader; `optimizer_ui.rs` isolates local evaluation settings and cancellable workers, with source stamps checked before selection and Apply. Apply installs a reviewed authoring candidate in one undo step. See [manual optimizer](MANUAL_OPTIMIZER.md).
- **Optimize for:** `auto_optimizer.rs` runs the bounded local search and `optimizer_readiness.rs` prepares nonlevel girdles. See [Optimize for](AUTO_OPTIMIZER.md).
- **Size / Yield:** `size_yield.rs` computes axis-aligned dimensions, optional level-rim measurements, fixed-shape ratios and invertible SG/carat estimates. Its calculator holds a hypothetical uniform scale and has no document mutation path. See [size / yield](SIZE_YIELD.md).
- **Cutting Assistant:** `cutting_assistant.rs` reads committed planes in instruction order, caches completed-tier solids and clips partial-tier prefixes. Temporary per-placement tags drive highlighting without modifying authored identities. `cutting_assistant_ui.rs` owns an isolated camera and source-stamped drag payloads; reorders use the atomic instruction reorder and reject stale or active-edit requests. See [cutting assistant](CUTTING_ASSISTANT.md).

## Outputs

`exports.rs` builds immutable GEM/ASC/OBJ/STL/DXF artifacts from the committed closed surface, with explicit loss and units reports. Faceting outputs group surviving planes by instruction order; mesh outputs use design axes, millimeters and outward faces. Unsupported ASC directions and depths are refused. `exports_ui.rs` separates review and destination validation from native Save and uses the same atomic output and backups. See [exports](EXPORTS.md).

`printing.rs` writes PDF cutting sheets, `graph_output.rs` and `media.rs` write graphs, images and GIFs. See [PDF printing](PDF_PRINTING.md) and [images and animation](IMAGES_AND_ANIMATION.md).

`offscreen_ui.rs` is an opt-in production UI GPU-rendering test at both target window sizes, requiring no native window or desktop input.

## Agent access

`agent_api.rs` defines design operations and inspection; `agent_tools.rs` implements the workflow tools (edits, proposals, analyses and outputs) on a copy of the design, installed back as one undo step. `agent_bridge.rs` carries desktop operations over a Windows named pipe guarded by the connection code and a revision check. `src/bin/gemcraft-mcp.rs` is the MCP server. See [design library and MCP](DESIGN_LIBRARY_AND_MCP.md) and the [security review](RELEASE_SECURITY.md).

## Dependencies

eframe/egui 0.36.2 with the wgpu renderer and embedded default fonts, plus serde/serde_json. Cargo.lock records exact transitive versions. Default eframe features are disabled; only what the app uses is requested. `rfd` provides native file dialogs and `windows-sys` atomic file replacement. No webview, analytics, updater, registration or runtime downloader is used; the only network listener is the opt-in phone/tablet companion.

The release package includes registry-provided dependency license notices. Crate registries and a build toolchain are development requirements, not runtime requirements. The MSVC target uses `+crt-static`; graphics drivers and system libraries remain platform dependencies.
