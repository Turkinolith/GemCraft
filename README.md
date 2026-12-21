# GemCraft

Offline gemstone faceting workspace for Windows, macOS and Linux. **GemCraft 1.0.2** includes live meetpoint reference geometry, a Cutting Assistant you can follow on a phone or tablet at the machine, a design library browser, and a hardened local Model Context Protocol (MCP) connection. An AI assistant connected through it can run the whole design workflow: open and save stones, cut and edit tiers, set the material, analyze, optimize, transform, export and print. See the [library and MCP setup guide](docs/DESIGN_LIBRARY_AND_MCP.md) and [release security review](docs/RELEASE_SECURITY.md).

![GemCraft main window with the Round Brilliant Highlite example open and a pending crown recut](docs/images/main-window.png)

![The gem render of Round Brilliant Highlite in quartz under the Studio light](docs/images/render-studio.png)

The pictures show **Round Brilliant Highlite** by Evan A. Williams (Australian Facet Designs, 1994), from [facetdiagrams.org](https://facetdiagrams.org/diagram/01-554-round-brilliant-highlite/) under CC BY-SA, cut in quartz. Its angles are for RI 1.74, so in quartz its 40° culet mains leak light at the centre of the stone. Open it from **Examples/Round Brilliant Highlite.gemcraft**.

Open **Meetpoints…** to select a corner or a position along an edge. **Face cut plane** looks along the active facet's normal. **Cut profile** lets you see cut depth and slope. Hover a target to preview depth before picking it. An off-center warning gives the angle from the first tooth, so you can review intentional offset meets as well.

Select a tier and choose **Tier actions > Frost tier** to frost every facet in it. Use **Frost Facets** in the shaded viewport, then click as many visible cut facets as you like: each click switches a facet between polished and frosted, and the shaded view and gem render preview the result. **Apply finish** changes them all as one undo step; **Cancel** or Esc leaves them as they were. Choose **Polish tier** when the whole tier is frosted to restore its polished finish. Native saves and undo retain the finish. The optical preview, image and animation use the same fixed rough-surface approximation, which scatters light like ground glass. Cutting Assistant and PDF instructions identify frosted placements.

The main **Material** strip spells out Refractive index, Dispersion and Specific gravity, with hover definitions on labels and values. It owns the preset, optical properties, stone color and sourced/custom density. Both optimizers and analysis tools use the shared values; Size / Yield uses the same density and preserves estimated dimensions when it changes. Render settings keeps lighting and quality controls. Material profiles retain custom specific gravity. Material properties now save and restore with each native design, with backward reading of versions 1–3. See [shared material](docs/SHARED_MATERIAL.md).

**Tools > Optimize for…** searches for straight-on return, sampled overall return, motion sparkle, spectral separation (Fire), or higher yield subject to the current face-up return. Review the proposed ratios, scores and optical preview, then apply in one undo step, reject, or hand it to the Manual Optimizer. It preserves outline, girdle, index teeth and explicit relationships within the Manual Optimizer's supported geometry subset. See [the automatic optimizer guide](docs/AUTO_OPTIMIZER.md).

**Optimize for…** now opens in a separate movable, resizable/maximizable Windows window, with a dock-back option. The larger preview has its own background, stone color and light-angle controls for visual inspection. These do not change scores or the saved material. Angle/depth changes remain visible beside the preview and use readable **to** labels.

The **wireframe light source** in detailed/optimizer renders now appears only in the background as you rotate the view. It sits farther away and is clipped clear of the gem's silhouette; the orbit circle and beam arrow are removed. Only exposed parts accept lamp drags, keeping hidden areas available for camera orbit. Drag the lamp to change light angles, or Shift-drag for fine movement. Azimuth/elevation controls remain available while hidden. **Render settings > Light guide** and the optimizer checkbox enable/disable it. Optimizer changes stay local and keep scores unchanged; exports exclude the overlay. See [the optical preview guide](docs/M3_OPTICAL_PREVIEW.md).

If the girdle prevents optimization, both optimizers now show measured rim height variation and the affected tiers. **Find compatible edits…** tests angle-preserving integer index/depth preparations. **Review proposed tier edit…** opens a verified candidate in the usual editor; only **APPLY TIER EDIT** commits it. Intentional nonlevel cuts remain valid, and the search never silently repairs them.

**Wavelength-dependent dispersion** now drives refraction, Fresnel reflection and TIR in the optical renderer. The Material strip provides B–G strength; Render settings > Dispersion / fire provides a toggle and 6/12/24 wavelengths; the **Spotlights for fire** lighting preset shows fire best. Sourced material defaults and custom values are supported; material libraries retain dispersion. This is an RGB-band approximation, not full spectral colorimetry. See [the dispersion guide](docs/DISPERSION_RENDERING.md).

Background color is selectable in Render settings, with Black/Grey shortcuts and a full color picker. Hold the mouse button to continue an orbit, index-wheel or depth drag outside the app window; release or focus loss ends the drag. Background color is included in saved lighting profiles and GPU image/animation exports.

While dragging the gear rim, the cutting viewport now shows a smooth rotating dial with upright numbers, a straight selection arm from the cutting-plane center, quiet symmetry markers and glowing alignment references. The external Index label stays clear of the stone where space permits. The helper is transient and the polished render stays free of index overlays. Integer tooth authoring is unchanged.

## Run

No account or network connection is required, only a graphics driver. See [installing GemCraft](docs/INSTALLING.md) for details.

- **Windows installer:** run `GemCraft-1.0.2-x64.msi`. It adds GemCraft to the Start menu and desktop, opens `.gemcraft` designs on double-click, and appears in Add or Remove Programs.
- **Windows portable:** extract `GemCraft-1.0.2-win64.zip` into a writable folder and open **GemCraft.exe**.
- **Linux:** install `gemcraft_1.0.2_amd64.deb` (Ubuntu 22.04 or later, Debian 12), or extract `GemCraft-1.0.2-linux-x86_64.tar.gz` and run `gemcraft`.
- **macOS 11 or later:** open `GemCraft-1.0.2-macos.dmg` and drag GemCraft to Applications. The app is not notarized, so the first time, right-click it and choose **Open**. M5.1 passes extracted-package startup and scoped native proportion editing, saving, reopening and undo checks, plus simulated input and offscreen GPU UI checks. Native displayed FPS and broader DPI/input verification remain open. Historical PDF and format evidence retains its original build and scope.

The portable ZIP and tarball ship a `portable-data` folder beside the program; while it exists, it holds recovery, preferences, recent-file paths and optional clean-session data, and outputs default to the program folder. Installed copies keep this data in your user profile instead (`%APPDATA%\GemCraft`, `~/Library/Application Support/GemCraft` or `~/.local/share/gemcraft`) and default outputs to `Documents/GemCraft`. If the data folder cannot be written, the app indicates session-only mode; File > Save can still write to a folder you choose. `GEMCRAFT_DATA_DIR` explicitly selects another data folder. One window owns recovery for each portable folder; additional windows show a warning and can still use native Save. Separate extracted folders provide independent recovery sessions.

## Gem render

![The gem render dock below CUT, with the Bench, Fire and Studio lighting presets](docs/images/gem-render.png)

![The Render settings window](docs/images/render-settings.png)

The gem render stays visible **below CUT on the right**. It mirrors valid pending cuts and tier edits and identifies them in the caption. Moving the plane clear or resetting the preview returns to the committed stone. Orbit or zoom inside the render pane independently of the cutting camera. **Expand** fills the main viewport with the render, and **Return to dock** restores the cutting view. The dock keeps a thumbnail while expanded. Focus view keeps the right render pane.

By default the render answers "how would this stone look on my bench right now?". The stone sits on a light, neutral bench mat under one broad daylight lamp, above the bench on the far side of the stone, with a dim room around it. Your head and shoulders block light from your side, which gives the face-up pattern of bright and dark reflections cutters judge stones by. The stone casts a soft shadow on the mat. The view looks down at the stone as a cutter would, and the zoom fits the whole stone to the render at any size or stage of cutting; wheel zoom is relative to that fit. The **Jeweller's bench** lighting preset restores this scene, and the **Bench mat** background swatch restores the mat colour. The light controls move the lamp, and the head and room move with it.

**One material, one lighting setup.** The stone material is set in one place, the main **Material** strip, and every render, tool preview, export and calculation uses it. Render settings shows it but doesn't change it. Lighting is shared the same way. Three presets switch it in one click, from the row under the gem render (**Bench**, **Fire**, **Studio**) or from the top of Render settings:

- **Jeweller's bench**, the default scene described above.
- **Spotlights for fire**, 320 tiny bright spotlights over a dim room and a dark display background, like a jeweller's showcase. Fire needs small sources: a stone splits each spot into colours only a degree or two apart, and a broad lamp blends them back to white. A heavily faceted cubic zirconia is full of coloured flashes here, while the bench's broad daylight shows mostly white brilliance, as it does in life.
- **Broad studio source**, one even lamp for judging overall brightness.

The lighting controls in the optimizer previews change the same shared lighting, so a light moved there is moved everywhere. Optimizer scores use their own fixed analysis lighting, so changing the lighting never changes a score. The design library's **Stone type** only previews library designs as another material; opening a design applies it to the Material strip. **Library…** on the Material strip opens saved materials; **Saved lighting…** in Render settings opens saved lighting profiles and PNG light maps.

Choose the **gear icon below the render** to open Render settings. It remains available while expanded. The panel provides the lighting presets, background, studio light controls and a collapsible **Quality and speed** section, and shows the current stone material. **Fast** uses 75% resolution and 4 antialiasing (AA) samples, **Balanced** uses 100% and 16 AA samples, and **Fine** uses 100% and 64 AA samples. You can also change resolution, samples per pixel and samples per update separately. A new pose starts with a complete ray per pixel. Later samples smooth facet boundaries and small details. Increasing the target resumes refinement, and changing resolution restarts it.

The right side retains the mast controls. The separate numeric index field has been removed; the moving wheel's fixed pointer/readout indicates and selects the active integer tooth.

**Stone** offers Quartz, Beryl (emerald), Topaz, Tourmaline, Peridot, Spinel, Corundum (ruby/sapphire) and Diamond, or **Custom RI**. Selecting a material fills its representative refractive index. Edit the RI directly to use a custom value; the label switches to Custom RI. The **Stone color** swatch opens the color picker. Changing material preserves that color and the light settings. Presets use approximate scalar RIs from GIA; they do not simulate birefringence or measured spectral absorption. [Preset values and sources](docs/MATERIAL_PRESETS.md).

**Studio light** exposes only azimuth, elevation, light color and intensity. Source size, environment and display response are fixed; radius and Exposure EV controls have been removed. Stone color is converted to internal absorption using a fixed 10 mm reference path, so longer paths darken naturally. The picker color is a transmission reference, rather than a promise that every visible facet matches the swatch. Optical settings remain session-only and do not modify cutting geometry, meetpoint relationships, pending cuts or suitability metadata.

With the other light sources, a soft light footprint beneath the stone fades into the background colour. It is projected from the stone's XY stage, so it turns with the view. Its position and shape follow azimuth/elevation, brightness follows light intensity and incidence, and colored light tints it. The footprint lies where the beam continues past the stone toward the stage, opposite the horizontal light direction. It is an inspection cue rather than a shadow or irradiance-analysis result; grazing spread is bounded, and light below the stage does not illuminate its upper face. The backplate is also visible through refraction, preserving background continuity.

The GPU traces Fresnel reflection, Snell refraction and total internal reflection through polished, homogeneous isotropic facets in air. For this single convex stone it sums the light escaping at each interface with its Fresnel weight, following the remaining internal reflection. It does not randomly choose one reflection or transmission, so the first image has no Monte Carlo lobe-selection grain. Deterministic subpixel sampling refines edges without blurring facets. Geometry, render-camera, lighting, material and resolution changes restart refinement. **Restart refinement** clears accumulated light. Internal size is shown in Settings; device allocation limits can reduce it while preserving aspect ratio. Only one compute dispatch is in flight. The last completed image stays visible until its replacement is ready, including during orbit, light changes and resizing. Rapid input coalesces to the latest requested scene. The finite **Path limit** defaults to 64 interfaces and can be raised to 256; any remaining internal light weight at that limit contributes black.

**Speed.** The render is built to stay smooth on heavy designs:

- **Hardware ray tracing.** On graphics processors with ray-tracing hardware (NVIDIA RTX, recent AMD and Intel), stones with 8 or more facets are traced through a hardware acceleration structure instead of testing every facet for every ray. On an RTX 5090 a 1,001-facet design renders about 50× faster this way. The result matches the per-facet method, which remains the fallback.
- **Finished light stops early.** A path inside the stone stops once the light it still carries is below 1e-4 of what it sees, far below one display level. The **Path limit** now only matters for light genuinely trapped by total internal reflection.
- **Baked bench shadow.** The jeweller's-bench shadow is computed once per stone shape and lamp position (64 directions over the lamp's disk), instead of shadow rays for every bench hit.
- **Wavelengths spread over samples.** With dispersion on, the first sample of every new pose traces every wavelength, so the image is in full colour at once. Later samples each trace about three interleaved wavelengths, cycling per pixel, so refinement is about four times cheaper for 12 wavelengths.
- **Short slices of work.** Each frame gives the render about 12 ms of measured GPU time (GPU timestamps where supported). Light scenes get several samples per frame; heavy ones are traced in bands of rows and shown once each sample is complete. Image and animation exports are split the same way, so no single job can trip the Windows GPU watchdog, which resets the graphics driver after about 2 seconds.

Together, at Fine quality, a 128-interface limit and 12 wavelengths, a 1,001-facet library design went from about 61 seconds to 0.05 seconds for 64 samples of the small render, and a full 3840 × 1200 render no longer resets the driver.

**Graphics processor.** Render settings lists every graphics processor. **System default** uses the one Windows uses by default. Choosing another runs GemCraft, its interface and its render, on that processor from the next start. The line below shows the processor in use and the accelerations it provides; everything it supports is enabled automatically.

The renderer supports wavelength-dependent dispersion and a fixed frost finish. Birefringence and inclusions remain outside the current optical model. The RTX 5090 hardware test checks analytical slab energy, noise reduction against the previous shader, completed-image retention and full 720p/5120×1440 images. Native displayed FPS remains open. See [optical model and validation](docs/M3_OPTICAL_PREVIEW.md) and [dispersion](docs/DISPERSION_RENDERING.md).

M3.2 removes the independent white hemisphere fill that could look like a persistent gray patch on nearly head-on facets. Illumination and the inspection footprint now follow the selected light color/intensity; zero intensity is black. Real surface reflections retain the light color, which can differ from the stone color. Some views will be darker than in M3.1.5.

## Export

![The Export committed stone window](docs/images/export.png)

Use **File > Export…**, choose GEM, ASC, OBJ, STL or DXF, and review what the format retains or loses. Enter a destination filename or choose **Browse…**, then **Export file**. A missing extension is appended; a different extension is rejected. Existing files require **Replace existing file**; their previous contents become `.bak`. Export leaves the native design, saved status, pending cut and undo history unchanged.

Relative filenames resolve beside GemCraft.exe; the resolved destination is shown before export. If that folder is unwritable, choose a writable absolute destination with Browse. No output is silently redirected into a profile folder.

These are snapshots of the **committed visible surface**, including remaining rough boundaries. Keep `.gemcraft` for relationships and editable history. Coordinates use millimeters and design axes. DXF declares millimeters; other consumers may require explicit unit selection. GemCraft's existing GEM/ASC import policy sets width to 10 mm, so reopen/import can require explicit size adjustment. GEM/ASC retain limited legacy text and scalar render RI, with names/notes flattened or truncated as reported. Mesh files omit material appearance and cutting instructions.

ASC refuses off-tooth directions and negative signed horizontal-plane depths rather than altering the design. GEM and mesh formats remain available. Independent readers verify 19 synthetic outputs; native GemCad/Gem Cut Studio/CAD interoperability remains pending. [Definitions, losses and validation](docs/M4_EXPORTS.md).

## PDF cutting sheets

![The Print cutting sheet to PDF window](docs/images/print.png)

Use **File > Print PDF…**, select **Modern** or **Classic**, enter a filename or Browse, then choose **Create PDF**. **Open created PDF** explicitly opens the result in your Windows PDF viewer for review or printing. The default layout is saved in Preferences. Pages are US Letter with four vector diagrams, ratios, metadata, integer indices (or explicit imported azimuths), cutting notes, comments and continuation pages. Diagrams are not actual-size templates. Existing files require replacement approval and retain a .pdf.bak backup.

Modern prints an authored RI suitability range when provided; Classic prints the active render RI. Unavailable measurements and unsupported text characters are reported. Native design, pending cut and undo history remain unchanged. [Layout, text support and validation](docs/M4_PDF_PRINTING.md).

Enable **Abbreviate facet annotations** in the print panel for **Crown 4 → C4**, **Pavilion 2 → P2**, and similar numbered tiers. It applies to both diagram labels and cutting rows. Full labels remain available; custom names and notes are preserved. This choice lasts for the current app session.

## Cutting Assistant

![The Cutting Assistant at facet 73, a C2 crown main cut to a meetpoint](docs/images/cutting-assistant.png)

Open **Examples/Round Brilliant Highlite.gemcraft**, then **Tools > Cutting Assistant…**. Begin shows the original rough. **Next Facet** advances one saved placement; **Next Tier** completes the current incomplete tier or advances to the next complete tier. The active facet appears amber when visible. Click an instruction row to complete that tier, or use **End** to show the finished stone. Drag/scroll inside the proof view to orbit/zoom; double-click resets that view.

Each step has a callout such as **Facet 18 (G2, index 87)** and **cut to meetpoint of 4 (P4, index 81) and 17**. Facets are numbered in cutting order. Each tier has a short code (P1, G2, C3) taken from its name, or from its side and order. The proof view labels each visible facet with its number; **Facet numbers on the stone** turns the labels off. The step buttons are in pairs, back on the left and forward on the right: facet, tier, then Begin/End. Each instruction row lists its facet numbers.

**Phone / tablet…** shows the Cutting Assistant on a phone or tablet beside your faceting machine, over your Wi-Fi. Scan the QR code and the device shows each callout, the angle and index in large type, and the stone with numbered facets. It stays in step with the PC, keeps working if the Wi-Fi drops, and can only step through playback, never change the design. See [Phone or tablet at the machine](docs/BENCH_COMPANION.md).

Playback leaves the design and pending cut unchanged. **Drag** handles reorder the saved instruction sequence immediately, in one undo step. The upper/lower half of a target row inserts before/after it. Construction order and meetpoint relationships remain unchanged. Sequence warnings identify missing meet stages/features or tiers that remove no material; playback does not silently repair them. Close retains saved reordering. Source directions stay exact and use azimuth labels rather than fractional machine teeth. [Transport rules and limits](docs/M3_CUTTING_ASSISTANT.md).

## Size / Yield Calculator

![The Size / Yield Calculator](docs/images/size-yield.png)

Open **Tools > Size / Yield Calculator…**. Edit length, width, total height, available crown/pavilion/girdle heights, or carat weight to calculate a uniformly resized version of the current shape. Choose a **Material SG** preset or type a custom specific gravity; changing SG changes weight while keeping dimensions fixed. SG is independent of the optical material/RI. **Use design size** restores actual dimensions and retains SG.

The calculator leaves the design, pending cut and undo history unchanged. To resize actual geometry, use **File > Scale / transform…** separately. Width/length are X/Y spans in design coordinates. Girdle defaults to **%W**, a fixed proportion; choose **mm** to use its thickness as a size driver. Component heights need level girdle rims. Overall dimensions/volume/mass still work on nonlevel girdles; missing measurements are labeled unavailable. U/W remains unavailable because its source definition is unresolved. Session estimates are retained on reopen; changing the document resets them to its actual size. [Definitions and limits](docs/M3_SIZE_YIELD.md).

## Manual Optimizer

![The Manual Optimizer grid with the unchanged 100% / 100% square previewed](docs/images/manual-optimizer.png)

Open **Examples/Round Brilliant Highlite.gemcraft**, then **Tools > Manual Optimizer…**. The default 5×5 grid compares pavilion/crown tangent ratios from 80–120%. Pavilion increases to the right; crown increases upward. Choose a completed square to inspect its rotatable **Preview** and **Graph**. The graph inherits the standalone Tilt Performance range, metrics and table-only preference when opened.

Use the horizontal **Pavilion range** bar below the grid and vertical **Crown range** bar at its right. Drag either handle to change an endpoint, or drag the filled band to move the whole range. Limits are 50–200%, with a minimum 1% span and 0.1% steps. Choose a gem preset beside **Local RI**, or edit RI directly to use **Custom RI**; the shared 23-entry catalog is also available in Render settings. Change ranges, divisions (3–12), local RI or lighting, then choose **Generate grid**. Drag across two or more cells to narrow ranges. **Apply candidate** commits geometry in one undo step and resets the pending cut; **Cancel** leaves the design unchanged. Local RI/lighting never replace main render settings or Material SG.

This first pass requires a finished design with a continuous vertical girdle and level upper/lower rims. It preserves the outline, girdle thickness, original rough dimensions, integer teeth and exact transferable meet relationships. Candidates that exceed the rough, lose facets, or cannot retain relationships are marked invalid. Unsupported girdles are explained rather than approximated. [Geometry and limits](docs/M3_MANUAL_OPTIMIZER.md).

## Tilt Performance

![Tilt Performance curves after Run analysis](docs/images/tilt.png)

Open **Tools > Tilt Performance…** and choose **Run analysis**. The GPU computes ISO, cosine, windowing and observer-shadow curves over X/Y tilts. Toggle curves and **Table Values**, scrub the cached preview, or click a graph point. The diagnostic image can show ISO, Cosine, Window, Head shadow or Angle rings. Cancel stops the sweep; relevant input changes discard stale results.

This tool uses explicitly labeled unit-white, nonabsorbing diagnostics and the current RI/interface limit. It preserves the studio light, stone color and design. Curves are normalized return/loss fractions, not a quality grade. Analysis state is session-only; graph/animation exports follow in M4. [Model and limits](docs/M3_TILT_PERFORMANCE.md).

## Light Path Viewer

![The Light Path Viewer with one diagnostic ray](docs/images/light-path.png)

Open **Tools > Light Path Viewer…**. Choose **Fire Ray**, then click the stone, or **Ctrl-click** directly. Drag to orbit, scroll to zoom, and use Top/Front/Side or double-click for Top. Select a ray and interaction to inspect its facet, incidence, Fresnel reflection/transmission and TIR. **Show transmission angle** draws the critical-angle cone at the selected internal interaction. The viewer follows the RI and path limit in Render settings. **Clear Rays** or **Ctrl-D** clears the list.

Blue rays come from the observer; amber continues internally; teal escapes. Reverse the arrows to follow illumination toward the eye. Power budgets show escaped, absorbed and unresolved RGB fractions rather than a quality score. Geometry changes clear stale rays; material changes retrace them. Rays/camera remain session-only and do not modify the design. [Model, workflow and limits](docs/M3_LIGHT_PATH_VIEWER.md).

## Cutting-plane preview

![The lap disk at a pending crown recut, with the affected facets in amber](docs/images/cutting-plane.png)

The translucent steel disk with an amber rim represents the flat lap relative to the stone; its grit rings and radial marks turn slowly so it reads as a lap. As on a faceting machine, the stone meets the lap part-way out from the centre, on the side away from the dop, so the arbor is never under the stone. It follows the **active tooth, angle and actual depth**, including the gap before first contact. Lower depth moves it through the rough; amber facets show the resulting cut group. Only one lap plane is shown, because symmetry partners are separate placements against the same physical lap. The stone stays fixed in the design coordinate system as the relative lap orientation changes. Orbit to inspect either side; the **Cutting plane** toggle hides it. The disk is a display aid, not a limit on the cutting surface or a simulation of the machine hardware.

## Interface themes and term help

![The Interface theme window](docs/images/themes.png)

**File › Interface theme…** shows a live preview of each theme: Graphite (the default), Midnight Slate (the original look), Ember, Studio Light, Aero and High Contrast. Click one to apply it at once; the choice is saved in your preferences. Aero has glossy bars, glass panels, gel buttons and an animated underwater backdrop. Every theme keeps amber for the pending cut and warnings, teal for the selection and violet for the term glow.

Hover a gemology term (crown, pavilion, girdle, table, culet, a tier, meetpoints and others) for a short explanation. When the term names a part of the stone, that part pulses violet in the 3D view. Optimize for… and Import / gear review number their steps and mark each one Done, Now or Waiting. Clicking a tier in the cut sequence opens its details in a small window beside the list.

## First cuts

![The mast controls: side, cut angle, depth and CUT](docs/images/first-cuts.png)

1. Keep **Gear 96**, **Index 96**, **Symmetry 4** and **Pavilion**.
2. Enter **45.00°** and **Depth 5.0000 mm**. Inspect the amber preview and press **CUT**.
3. Drag the stone to orbit; scroll to zoom. Crown, Pavilion, Front and Isometric above the viewport change the view.
4. Choose **Crown**, **32.00°**, **Depth 4.5000 mm** and press **CUT**.
5. Select a tier in the left panel and choose **Edit tier**. Edits affect its whole explicit tooth group. **APPLY TIER EDIT** commits one undo step; **Reset preview** cancels the draft.

The initial rough is **10 × 10 × 10 mm**. Depth is perpendicular plane distance from the centered origin; lower values cut deeper. Angle is measured from the table plane: 0° is a horizontal table/culet, 90° a vertical girdle. File > Rough dimensions changes the starting block and regenerates cuts. It does not scale the finished gem or optimize angles. The view frames the rough dimensions automatically.

## Parametric example

![The cut sequence with a tier selected and its details window](docs/images/tier.png)

Use **File > Open** to open **Examples/Meetpoint Demo.gemcraft**. It contains a girdle driver, a pavilion linked to a girdle edge at 35%, and a crown linked to a subsequent edge at 75%.

1. Select **G1 · girdle driver**, choose **Edit tier**, change depth from **4.0000** to **3.5000 mm**, then apply. Both dependent depths should update while their 43° and 32° angles remain unchanged.
2. Edit **P1** and open **Meetpoints**. Inspect its stored stage and percentage along the marked A–B edge. Change angle to see depth recalculate.
3. Undo/redo. Save a copy, reopen it and edit the driver again. Relationships persist; undo history starts fresh after opening.
4. Select a tier and choose **Make facet independent** for asymmetric editing. Facet identity and supported relationships are retained. Missing or ambiguous rotated targets produce an error instead of silently dropping links.

## Meetpoints and invalid edits

![Picking a meetpoint vertex: every target is circled](docs/images/meetpoints.png)

For a new cut, open **Meetpoints** and choose **Pick vertex** or **Pick edge**. **Latest committed geometry** follows the stone as you make cuts with the panel open. To pick from a specific earlier stage, choose it under **Reference geometry**. When editing a tier, **Before this tier** follows its latest valid predecessor. Click a highlighted corner or edge in the viewport, and orbit or zoom to reach other features. Up to two meets are supported. Edge positions default to a percentage from the labeled **A** endpoint, and you can switch to millimeters from A.

The chosen index and angle drive the cut; the solver recalculates depth for the **first listed tooth**, and other facets in the tier share that depth. Two targets must lie on a plane with that chosen orientation. It never substitutes another angle or fractional tooth. **Keep persistent links** defaults on; turn it off explicitly for a one-time snap. **Override calculated depth** permits a manual trial, but an unmet stored relationship remains invalid until repaired or deleted.

Invalid existing tiers retain their authoring records and warnings. The viewport labels partial geometry and excludes failed tiers from its solid. You can apply an invalid edit for subsequent repair, undo it, retarget/delete links or delete the tier. New cuts are blocked while the document has invalid tiers. Parent deletion attempts a valid, unambiguous replacement from its immediate construction predecessor, reports the re-parented meet count, and retains unresolved relationships as invalid.

Targets refer to authored planes at their recorded construction stage, rather than transient mesh vertex numbers. A later cut trimming a feature does not alone break an earlier construction meet. An upstream change removing the feature at its referenced stage does invalidate it.

## On-demand girdle symmetry check

![The Girdle symmetry check window after Run check](docs/images/symmetry.png)

Choose **Check girdle symmetry…** in the left panel, select the requested rotational order, then **Run check**. The tool compares the selected pavilion/crown-to-girdle seam after one symmetry step about the design Z axis. Red circles mark sampled mismatches. This is a check against your requested symmetry, not a judgment that asymmetry or chirality is wrong. Nothing runs automatically during cutting.

The first version keeps angles and gears fixed. It tries integer phase shifts of one regular tier at a time, plus unlinked depth matching to peers of the same angle and facet count. Stored meet relationships remain intact. Results show the exact before/after teeth, depths, sampled residual and design-volume change. **Preview proposal** displays a clearly labeled uncommitted result; **Apply this repair** is explicit and undoable in one step. A pending cut can be included in the check and remains uncommitted when a repair is applied. Changing the design or pending inputs invalidates stale proposals. Close the dialog to leave the design unchanged; an applied edit can be undone normally.

Try **Examples/Girdle Phase Mismatch.gemcraft**: two fourfold 45° tiers use 96/24/48/72 and 85/13/37/61, with an eightfold girdle. An eightfold check reports about **0.120870 mm sampled rotational seam deviation**. Its preferred proposal shifts the second tier by -1 tooth to 84/12/36/60, retaining both 45° angles and their 3.532500 mm depths. A fourfold check accepts the original pattern. This is a synthetic reconstruction of the reported case, not an imported user file.

The metric is sampled 3D point-to-seam distance after ±one rotation step, using seam vertices and quarter/midpoints. It is not a proof of exact symmetry between samples or a measurement of facet area, girdle thickness or physical-machine accuracy. Default tolerance is 0.001 mm. This bounded first search supports orders 2–32, up to 512 visible faces/vertices and 256 trials. A proposal can improve a mismatch without fully resolving it; the residual and tolerance status are explicit. No suggestion means no improving edit was found in this search, not that a solution is impossible. It does not add facets, infer constraints, change angles or optimize optics. Searches run in a cancellable background job.

## Import source designs and review gears

![The Import / gear review window for an ASC file](docs/images/import.png)

**File > Open** and **Browse designs** accept `.gemcraft`, `.gcs`, `.gem` and `.asc`. Source imports first open a review; your current committed design stays unchanged until you choose **Open source geometry** or **Open editable copy**. The normal unsaved-change prompt protects the existing design. Parsing and browser previews run in background jobs. Cancel leaves the document intact.

Try **Examples/Off-tooth Gear Review.asc**. This is an original synthetic fixture with directions between gear-96 teeth. The review reports the conflict and suggests compatible gears, including **80**. Available authoring/review gears are **32, 64, 72, 77, 80, 84, 88, 96, 120 and 360**; suggestions never invent another count. Suggestions check every source facet direction, using a stated **0.0000001° azimuth tolerance**; this numerical tolerance is not a claim about physical machine accuracy. A horizontal table/culet has no meaningful index direction.

- **Open source geometry** retains interpreted planes without tooth rounding. It opens an unsaved GemCraft copy; source files are unchanged. Save as `.gemcraft` to retain it. Existing source tiers show a source-direction notice and require review before integer editing. You can add new integer-index cuts and explicitly chosen meetpoints, and uniformly scale the whole design while retaining its source directions.
- **Preview editable integer-index copy** shows proposed integer teeth, angular adjustments, depths, volume change and any invalid tiers. Choose a compatible gear, review, then **Open editable copy** or **Apply reviewed conversion**. The latter is one Undo step, including any needed tier splits; Undo restores the source planes. Existing authored tiers keep their own gears and relationships.
- If no supported gear fits, keep the source geometry or explicitly enable **nearest-tooth adjustment**, preview it, and decide whether to apply. The app does not silently round directions or infer meetpoint relationships. Invalid results remain explicit and need repair/deletion; acceptance requires acknowledgment.

The authoring controls continue to accept integers only. Source index labels can use a different convention; compatibility and conversion use actual normals in GemCraft's fixed clockwise coordinate frame. GCS tier mast depths can differ from actual facet distances, so the importer reconstructs planes from facet polygons. Source coordinates have no established physical units: the initial imported **X width is 10 mm**, preserving shape ratios and the source origin. The review shows physical width; use Uniform size to set a different size.

Original source bytes remain in native saves for provenance and uninterpreted fields. Positive GCS tier frosting maps to GemCraft's fixed frost finish. Guides are excluded from cuts. Hidden source tiers still contribute to construction geometry. Unsupported information is reported and remains in the original data. ASC/GEM headings and footnotes are retained without guessing author/date. No source cutting notes, symmetry or coincident-looking meets become automatic relationships.

Standard source layouts are covered by the reference fixtures; unknown/malformed variants fail clearly. Inputs are limited to 2 MiB, 256 tiers, 360 facets per tier and 1,024 cutting facets in the geometry mapper. Native saves are limited to 8 MiB. Open/unbounded, inconsistent or unsupported geometry is rejected rather than supplemented with guessed rough faces. Native Save refuses GCS/GEM/ASC paths; source write-back is not supported.

## Scale and transform

![The Scale / transform window](docs/images/transform.png)

Use **File > Scale / transform** outside a tier edit. These operations work on committed geometry; applying clears the pending cut. Choose an operation and **Build preview**. Inspect the labeled viewport and per-tier angle, index and depth changes, then **Apply transform** or **Cancel**. Apply is one undo step. Details scroll while Apply/Cancel remain visible at the baseline window.

The **Edit** menu also provides **Resize girdle…** and **Crown / pavilion tangent ratios…** with live shaded/detailed drafts, independent side controls and fine sliders. These preserve the outline, teeth, relationships and original rough when an exact map is possible; unsupported cases explain why and leave the design unchanged. See [proportion editing](docs/M5_PROPORTION_EDITING.md).

- **Uniform size** scales physical rough dimensions, depths and absolute edge distances together. Angles, teeth and edge percentages stay fixed.
- **Axis proportions** scales X/Y/Z independently and recalculates geometric cutting angles. A group needing different angles or depths becomes independent tiers with stable facet identities. Existing links and captured parent stages must transfer to the resulting tiers. Exact mode rejects directions between teeth.
- **Rotate by gear teeth** turns the complete design and its rough clockwise. Every affected tier must land exactly on teeth of its own gear, including designs using multiple gears.
- **Rotate crown / pavilion** shifts sloped facets on each side independently using whole teeth. Start with **Examples/Optimizer Demo.gemcraft** on gear 96. A six-tooth shift is rejected with **Lock girdle symmetry** enabled and can be previewed by unlocking. A 12-tooth shift matches this demo’s girdle symmetry. The lock requires a continuous level girdle and checks both rims after solving linked depths. Review the changed indices and any girdle or meetpoint warnings before applying.
- **Flip crown / pavilion** turns the complete stone 180° about Y, preserving handedness. User-authored tier names stay as entered; the cutting side changes.

In **Axis proportions**, enable **Preview nearest whole teeth** and choose **Build preview** to review a scale that falls between gear teeth. The report shows the proposed integer indices and the largest azimuth correction within each tier. If several facets in a tier would land on the same tooth, choose a smaller aspect change or a different gear. Meetpoint relationships replay against the proposed geometry. A failed link stays visible for repair or deletion if you explicitly keep the invalid tier.

These are geometric operations, separate from optical angle optimization. Uniform scaling is also separate from **Rough dimensions**, which changes only the starting stock. After rotating a rough, those dimensions describe its local edges. Missing/invalid relationships remain explicit. If a candidate contains invalid tiers, review their errors and explicitly choose to retain them before applying.

## Order, information and browser

![The Design information window](docs/images/information.png)

Select a tier to reveal **Hide tier** or **Show tier**, and **Preform** below the cut list. Hiding updates both interactive previews by replaying the remaining solved planes. Construction and meetpoints still use every committed cut, as do measurements, analyses and exports. Imported GCS visibility flags use the same preview behavior. Both controls support Undo and persist in the design.

Use **Edit tier** below the list to open the selected cut, or **Tier actions** to delete it or make one of its facets independent.

**Construction** shows all authored tiers. **Instructions**, cutting PDFs and Cutting Assistant omit tiers whose facets have all been cut away. **Preform** keeps one of those tiers in the sequence. Tiers needed by explicit meetpoints and invalid tiers also remain listed.

The left panel has **Construction** and **Instructions** views. Select a tier and use **Move up/down** to reorder the active list. Construction changes regenerate dependencies; references to stages now occurring later remain invalid until repaired/deleted. Instruction changes leave construction geometry and relationships unchanged. Sequence warnings identify parents not yet cut, meet features removed by intervening cuts, invalid tiers and cuts removing no material. These warnings do not automatically reorder the design.

**Reverse instruction indices** changes instruction numbering only. The stone and the physical authoring controls keep their clockwise convention; the alternate numbering is labeled in Instructions. Explicit/asymmetric tooth lists are displayed from the stored facets.

**File > Design information** edits title, author, date, shape and comments, plus stored print header/footer text. **Edit tier** includes cutting notes. Changes participate in undo and native saving. Optional RI and size suitability ranges and the shape selector are available as design information. They do not select optical material properties. PDF output remains ahead.

**File > Browse designs** scans a selected folder in the background, with parent navigation, a folder chooser, filename filter and recent files. Select a `.gemcraft` file for its geometry/information preview, then **Open selected design**. Preview does not replace the current document; opening uses the normal unsaved-change prompt. Listings are nonrecursive and bounded to 2,000 displayed entries / 10,000 scanned entries. GCS/GEM/ASC files use the same import review. File > DataVue collection now searches local DBF/STO indices and opens linked ASC members read-only; unavailable records remain listed.

**File > Preferences** sets angle display precision (2–4 decimals), the default gear for new designs, the designs folder, default author for new designs, Windows-versus-internal Open, and optional restoration of the last clean session. Restore defaults resets the draft settings while keeping recents; Apply is explicit. Display rounding does not alter authoritative angles; nudges remain 0.01°. Preferences stay beside the executable; write failures leave session-only changes and a visible message.

## Save and recovery

![The File menu](docs/images/file-menu.png)

**File > Save / Save as** writes versioned `.gemcraft` JSON containing dimensions, integer teeth, identities and relationships. Opening regenerates geometry. M5.4 reads versions 1–6. Frosted designs save as **version 6**. Designs using Hide or Preform alone use version 5. Other designs use version 4 with per-design material. Use Save as to keep supplied examples or older copies intact. Saves use atomic Windows replacement and keep the previous contents in a **`.gemcraft.bak`** file when overwriting.

An asterisk marks unsaved changes. New/Open/Close offers Save, Discard or Cancel for the committed design. Pending previews are not saved until CUT/APPLY. Recovery snapshots changed committed designs every 30 seconds; **File > Write recovery now** forces a snapshot. A later launch offers an unsaved recovered copy without overwriting the original design. Recovery errors appear in File. Recovery is crash protection, not a replacement for Save. The optional clean-session setting restores the last saved baseline after a normal close, never discarded edits or an old undo stack. Crash recovery takes priority. Another window cannot restore or overwrite the owner's session. If the original saved file changed or disappeared, restoration opens an unsaved copy and explains why.

## Controls

![The gear rim, symmetry, Material strip and view controls](docs/images/controls.png)

| Control | Action |
|---|---|
| Gear rim | Drag integer teeth beneath the fixed pointer; click a tick or available guide to center it |
| Index guides | Show latest-tier cut/quarter/half markers on the rim and Crown/Pavilion ring |
| Index | Integer physical tooth; 0 and the gear's final tooth mean the same direction |
| Symmetry | Equal spacing must divide the gear; incompatible counts explain the error and block CUT |
| Depth slider | Full range; hold Shift while dragging for fine 0.0001 mm movement per point |
| Integer teeth during tier edit | Explicit asymmetric tooth set; the rim shifts the entire set |
| Left drag / wheel | Orbit / zoom |
| Double-click / Isometric | Reset view |
| Solid / Edges / Hidden edges / Before cut | Inspect geometry and overlays |
| Cutting plane | Show/hide the translucent lap surface at the selected tooth, angle and depth |
| Focus view | Hide side panels |
| Ctrl+Z / Ctrl+Y | Undo / redo committed edits outside text fields |
| Ctrl+N / Ctrl+O | New / Open |
| Ctrl+S / Ctrl+Shift+S | Save / Save as |
| Escape | Reset preview outside text editing/dialogs |

The depth field and full-range slider stay visible above CUT/APPLY at the baseline layout. Extra tier/angle controls scroll separately. Hold Shift during a drag for fine depth; **Fine active** beside Depth confirms Shift is detected. Modifier changes do not move the depth by themselves, and mouse-up keeps any final fine segment at fine sensitivity even if Shift was released first. Direct numeric entry remains available. Angle nudges use 0.01°. Calculations retain f64 precision; display rounding does not change an untouched authoritative value.

## Quarter and halfway index guides

![Crown view with the index guides on the ring around the stone](docs/images/index-guides.png)

**Index guides** shows the latest valid directional tier's cuts in green, quarter/three-quarter points in blue, and halfway points in purple. They appear on the draggable rim and on the numbered ring around the stone in **Crown** and **Pavilion** views. The reference is the last useful tier in construction order; a flat table/culet is skipped. Uneven/asymmetric tooth sets use each actual gap separately. Changing cutting-instruction order does not change this reference.

On gear 96, a fourfold tier at96/24/48/72 produces quarter markers at6/18 and a halfway marker at12 between96and24, with the same subdivisions around the wheel. Hover a marker for its tier and integer tooth. Clicking a valid marker on the rim selects that tooth; dragging still moves in whole teeth.

An **x/cross** means a guide lies between physical teeth. It is a visual position, not a fractional authoring option; clicking it leaves the selected tooth unchanged. For example, sevenfold cuts on gear77 have11-tooth gaps, so the midpoint is not a real tooth. Dense patterns keep tick marks while reducing labels. The toggle controls both rim and top-view guides. These guides neither alter geometry nor create meetpoint relationships.

## Limits

- Convex solids; up to 256 tiers, 360 facets per tier, two meets per tier, standard authoring gears up to 360, rough dimensions 0.1–1000 mm per axis, native files up to 8 MiB. Bounds are not performance guarantees; near-degenerate geometry can be rejected.
- The example is synthetic, not an imported or reconstructed Gram Lone Star. Asymmetric patterns use explicit teeth; pattern-authoring refinements remain ahead.

Read the offline guides: [images/animation](docs/M4_OUTPUTS.md), [DataVue](docs/M4_DATAVUE.md), [materials/light maps](docs/M4_ASSETS.md), [hidden tools](docs/M4_HIDDEN_TOOLS.md), and [first facets](docs/OFFLINE_HELP.md). The Help window embeds these instructions. Examples include a generated light map/profile and a clearly marked synthetic DataVue collection.


## Build

Building needs Rust 1.95 or later. On Windows, install the MSVC C++ build tools; on Linux, the GTK 3, X11, Wayland and xkbcommon development packages; on macOS, the Xcode command-line tools.

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked --release
```

Release packages, which never overwrite an earlier build (bump `BUILD` in `src/app.rs` first):

- Windows zip and MSI: `./scripts/package.ps1` (installs WiX 5 into `.tools` on first use)
- Linux `.deb` and tarball: `bash scripts/package-linux.sh`
- macOS `.dmg`: `bash scripts/package-macos.sh` on a Mac

The ZIP includes a static C runtime, dependency notices, design/lighting/synthetic-collection examples and the offline guides linked above. `--diagnostics` writes opt-in local geometry/UI/optics diagnostics in portable-data; those are not design files. Nothing is transmitted. Additional architecture, milestone evidence and parity tracking remain in the source workspace.

## License

GemCraft is licensed under the [PolyForm Noncommercial License 1.0.0](LICENSE.md). You may use, study, change and share it for any noncommercial purpose: personal use, hobby cutting, study and research, and use by charities, schools and public bodies. As an additional permission from the copyright holder, hobby cutters may use GemCraft to design and cut stones they occasionally sell. Selling GemCraft itself, or using it in a faceting business or for paid cutting work, needs separate permission from the copyright holder. Third-party components keep their own licenses; see `THIRD_PARTY_NOTICES.txt` in each package.

The **Round Brilliant Highlite** example (`assets/examples/Round Brilliant Highlite.gemcraft`) is Evan A. Williams's design from Australian Facet Designs (1994), published on [facetdiagrams.org](https://facetdiagrams.org/diagram/01-554-round-brilliant-highlite/) under CC BY-SA. That file and the screenshots in `docs/images` that show it are shared under the same CC BY-SA license, not PolyForm Noncommercial.
