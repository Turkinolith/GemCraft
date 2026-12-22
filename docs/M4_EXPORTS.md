# M4.1 Surface exports — 0.4.0-m4.1.0

File > Export opens a separate review panel, with the five source formats in their documented order: GemCad GEM, GemCad ASCII, OBJ, STL and Autodesk DXF. Initial selection is OBJ; the source default was unspecified. Format selection and loss information are visible before choosing a file. Browse uses a native Save dialog filtered to the chosen format; the in-app filename field can be used directly. This replaces the source native dialog's five-choice type list with an explicit pre-export review.

Export writes the committed visible surface, never the pending cut. Invalid construction/partial documents are refused. Remaining original rough boundaries are included as ordinary surface planes/faces, with an explicit note. Removed/hidden cuts, the original rough model/frame, stable IDs, relationships, construction history and undo state are not exportable authoring data. Native `.gemcraft` remains the editable source. Export does not mark it saved or change its filename, recovery state, pending cuts, cameras, render settings or undo history.

## Geometry and formats

All coordinates are f64 design-axis positions multiplied by 5 mm per model unit. No implicit translation, recentering, rotation, resizing, angle optimization or tooth rounding occurs. Closed outward-wound convex faces come from the geometry engine. Facet triangulation is a fan with consistent outward order. Normals are per-face. Thin features may be rounded by consumers that reduce precision, even though the text writers use 17 decimal places and GEM uses f64 values.

| Format | Encoded representation | Key limits and losses |
|---|---|---|
| OBJ | Shared vertices, flat `vn` normals, one polygon/group per visible facet, no MTL file | No cutting notes, document metadata, scalar RI or optical/material appearance. Coordinates are mm; OBJ consumer unit selection remains external. |
| STL | ASCII triangular surface with outward normals; `GemCraft_mm` solid name | No standard unit tag, cutting metadata or appearance. Set millimeters in consumers. |
| DXF | AC1015 header, `$INSUNITS=4`, triangular `3DFACE` entities on layer 0 | Fan diagonals/degenerate fourth edges are marked invisible; no cutting metadata, colors or optical properties. Minimal geometry-only DXF, not a DWG/solid modeling database. |
| GEM | Binary normals/polygons grouped by surviving instruction tiers, plus rough boundary group; scalar RI and eight text slots | Y and polygon winding are reflected into GemCad coordinates. Up to 256 surviving groups/1024 faces. Legacy text is Windows-1252, single-line, at most 255 bytes per record; substitutions/truncations are reported. |
| ASC | GemCad 5.0, explicit plane record per surviving face, integer tooth, scalar RI, title/headers/footers and limited facet notes | Surviving faces follow instruction order, then rough boundaries. Group names are regenerated as whitespace-free per-face names. Up to 256 records. Off-tooth normals and negative signed horizontal depths are refused. |

GEM/ASC title plus three header slots and four footer slots are emitted. Other author/date/shape/comments, suitability ranges, original import provenance and source-specific metadata are not emitted. Names/notes are flattened; non-Windows-1252 text becomes `?`, and long records are truncated with a report note. Scalar RI is copied from the main render when generating the export; SG, lighting, color, dispersion and material presets are independent and omitted. No symmetry or persistent relationships are inferred from a surviving mesh.

ASC uses a signed gear/reference conversion (`g -gear gear/2`) so its coordinate convention represents GemCraft's integer teeth exactly, including odd gears where the reference can be half a tooth. That reference is an origin convention, not a fractional selectable authoring index. Each actual facet position must resolve to a whole tooth within the fixed direction tolerance; otherwise export is refused with a gear-review suggestion. Arbitrary source directions still export exactly through GEM or mesh formats. Horizontal plane offsets below zero cannot be represented faithfully by the supported ASC interpretation; choose another format or explicitly recenter through separate authoring operations. The exporter never silently fixes either condition.

GEM/ASC unit conventions are not established as physical mm by the source evidence. Their coordinate numbers are emitted in mm, but applications may normalize them. In particular GemCraft's existing importer intentionally normalizes the X width to 10 mm. Export/reimport through that path therefore preserves shape, rather than automatically restoring physical scale. Inspect the import scale message and use an explicit scale operation as needed.

## Destination and errors

Missing extensions are appended. A conflicting extension is refused, protecting `.gemcraft`/`.gcs` files from an accidental format mismatch. The selected format and filename must agree. Replacement is explicit and revoked when the reviewed source, format or filename changes. Existing output is backed up as `.bak`, using the existing same-folder temporary file, flush and atomic replacement code. A failed output retains the last valid artifact and displays the error; Cancel creates no output and changes no native design state. The destination folder must already exist. Exports are limited to 32 MiB. Reports are shown in the panel and build evidence; the app does not silently create sidecar files.

Relative filenames resolve against the executable's folder, with the resulting path displayed before writing. Browse starts there unless an existing destination folder is available. Unwritable folders produce an error; the user chooses another absolute destination. There is no silent profile/CWD fallback. Odd-gear 77 finished geometry is included in the codec tests to check that the ASC origin-reference convention retains whole facet teeth.

## Verification

`exports.rs` owns pure encoders, reports, destination validation and the atomic writer adapter. `exports_ui.rs` owns the review and filename/type controls. Five domain tests cover deterministic formats, f64 geometry, asymmetric/oriented rough, legacy text/record safety, unsupported ASC cases, invalid designs/RI, extensions, refusal of replacement, successful backups and write failures. App tests at 1264×680 and 5120×1440 use actual controls to choose every format, type destinations, write files, replace with backups and Cancel. They verify byte-identical authoring, clean saved status, unchanged pending fields/cameras/optics and no undo entry.

`examples/generate_exports.rs` generates cube, finished octagon, asymmetric oriented rough and imported off-tooth fixtures.

The production UI is GPU-rendered offscreen at both target layouts. Round trips establish encoding and geometry; they do not prove every external application's import behavior or binary GEM variant support.

Format references: [Autodesk 3DFACE codes](https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-DXF/files/GUID-747865D5-51F0-45F2-BEFE-9572DBC5B151.htm), [DXF header/unit codes](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-A85E8E67-27CD-4C59-BE61-4DC9FADBE74A.htm), [Autodesk ASCII STL import syntax](https://help.autodesk.com/cloudhelp/2015/ENU/MoldflowInsight360/files/GUID-D99EBE4D-4C49-4BCB-85D2-D58CC10B913C.htm). GEM/ASC records use the existing source-derived parser/spec evidence in `src/interchange.rs` and `analysis/ui_core_spec.md`; exact source export details that were unknown remain identified above.
