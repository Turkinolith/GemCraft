# PDF cutting sheets

Use **File > Print PDF…**. Choose **Modern** or **Classic**, review the page count and notes, enter a filename (or use Browse), then choose **Create PDF**. A successful output enables **Open created PDF**; this explicit button asks Windows to use its associated PDF viewer. Nothing opens automatically. Printing to paper, printer choice and copies belong to that viewer.

Both layouts generate US Letter pages, 612 x 792 points, with selectable text and vector diagrams. Modern places its summary at left and four projections in a 2 x 2 arrangement at right. Classic places three projections across the top and the fourth beneath them, beside the summary. Each diagram fits its own frame: **these are not actual-size cutting templates**. The projections show the committed stone, surviving rough boundaries, short tier labels, crown-view major gear labels and overall projected dimensions in millimeters.

Turn on **Actual-size sizing chart (millimeters)** in the same window for exact physical crown and front outlines at 5, 6, 7, 8, 10, 12, 14 and 16 mm width on US Letter pages. Print at 100% (actual size) and check the 50 mm ruler. The chart neither scales nor modifies the design. Highly elongated shapes that cannot fit a page are rejected, and printer calibration remains your check.

Enable **Abbreviate facet annotations** in the print panel to use **C4** for **Crown 4**, **P2** for **Pavilion 2**, and similarly numbered Crown/Pavilion tier names. The same labels appear inside the diagrams and in the cutting table. Full labels are the default; the choice lasts for the current app session and works with both layouts. Custom names, notes, section headings and native design names stay unchanged. Changing the option refreshes the sheet and clears any prior overwrite approval.

Cutting instructions use saved instruction order and Pavilion/Crown section transitions. Each row includes the tier name, cutting angle, integer tooth list and gear, and authored cutting notes. Table/culet cuts are labeled explicitly. Imported source directions remain labeled azimuths; they are never rounded into integer teeth. When an imported tier has several angles, the direction cell pairs every angle with its direction and the angle cell says "varies". Angle display uses the Preferences setting (2-4 decimals) without changing stored geometry.

Long index lists, tier names and cutting notes wrap. A row may continue across a page, with repeated instruction headings and a continuation label. Comments and footer notes flow after the instructions, with numbered continuation pages. Short titles remain prominent; long titles shrink, then flow in full in a separate section if necessary. Author/date appears when custom Header 1-3 fields are empty; custom headers replace that compact attribution. Any text shortened in the first-page summary is repeated in full after the instructions.

**Modern RI** prints the authored suitability range when its endpoints differ; otherwise it prints the active render RI to two decimals. **Classic RI** always prints the active render RI to three decimals. These values deliberately have different meanings when a suitability range is authored. Size range and shape are preserved. Ratios use the Size/Yield definitions; undefined T/W, crown/pavilion values and U/W say "unavailable". U/W is not inferred because its source dimension is unresolved. Normalized volume is V/W^3, not a weight estimate. Visible face counts include surviving rough boundaries; authored tiers can include earlier cuts that no longer leave visible facets.

Choose the default layout in **File > Preferences… > Default PDF layout**. This persists in the portable preferences folder and defaults to Modern for older preference files. Changing the layout in the print panel affects that output only.

Relative filenames resolve beside GemCraft.exe; the destination is displayed before writing. A missing extension becomes .pdf. A mismatched extension is rejected. Existing output requires explicit replacement; its previous contents become .pdf.bak through the existing atomic writer. An unavailable or unwritable destination reports an error with no silent profile-folder fallback. Changes to the design, layout, render RI or display precision refresh the artifact and revoke replacement approval. Invalid construction tiers block output.

PDF creation and cancellation leave native design bytes, native saved status/path, pending cuts, undo history, render settings and cameras unchanged. Output is bounded to 256 pages and 32 MiB; exceeding a limit reports an error instead of silently dropping text.

## Text limits

The offline Rust writer uses PDF standard Helvetica and Helvetica-Bold, WinAnsi encoding, and vector paths. No Python, PDF library installation, network connection or font download is needed at runtime. The standard fonts are not embedded. Western accented characters and common Windows-1252 symbols are supported. Unsupported characters become `?`, with explicit U+ character codes in the review and sheet notes; Unicode dashes normalize to ASCII hyphens. Native metadata retains its original text.

The layouts use US Letter pages with explicit pagination and show the RI the design was optimized for. They are not pixel-identical reproductions: comments/footers flow after instructions, title typography differs, dimension labels show projected overall spans, and table/count formatting is simplified. Only short tier names are labeled inside visible facets. Unsupported characters are reported, not silently presented as supported Unicode.

## Verification and review

The production controls are exercised with simulated input at 1264 x 680 and 5120 x 1440: opening from File, selecting both layouts, typing output paths, creating PDFs, approving backup replacement, and cancelling. State preservation, invalid-artifact clearing, extension/failure paths and preference compatibility have automated checks. The Windows viewer button is visible after successful creation but is not activated during headless tests.

Ten production-generated PDFs cover both layouts for a finished design, rough cube, off-tooth import, mixed-angle asymmetric source geometry and long notes/headers. Independent pypdf strict parsing and pdfplumber checks verify Letter page boxes, character bounds, vector content, page counts, metadata/RI values and complete long notes. Poppler renders every page for visual inspection. Production GPU UI rendering is offscreen; it does not capture or control the desktop or establish native displayed FPS.

Native PDF association, Browse behavior, printer output, driver margins and native DPI remain unverified. Review a real design in your PDF viewer before using it as a cutting worksheet.
