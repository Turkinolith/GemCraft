# GemCraft security review

GemCraft 1.0.0 ships the desktop app and the local MCP executable for Windows, macOS and Linux. Regular faceting, design searches, and agent sessions work offline. The program opens network connections only for the phone/tablet companion, and only while you share it. It opens browser source links and the system viewer for reference PDFs and images only when you ask.

## 1.0.0 review

- **Phone / tablet companion.** It is off until you choose **Phone / tablet…** and stops when you choose Stop sharing or close GemCraft. It serves plain HTTP on the local network. Every data and command request needs the 20-character pairing key from the QR code (100 bits from the system random generator), compared in constant time. You can issue a new key at any time. Phones can only step playback (begin, end, next/previous facet or tier, go to a placement); they cannot edit, open or save designs or read files. Request bodies are limited to 256 bytes and the server accepts at most 24 connections. New in 1.0, requests must name the PC by IP address or `localhost`, so a web page cannot use DNS rebinding to reach the companion through your browser. The page is sent with a content security policy and framing is refused. Anyone who sees the QR code or link can follow your progress until you issue a new code. Traffic on your Wi-Fi is not encrypted, so share only on a network you trust.
- **Desktop MCP (Windows).** Reviewed again without changes. The pipe name and access key are separately random, the pipe's access list admits only the current logon session, remote clients are rejected, and requests and responses are size-limited.
- **Files.** Reviewed again without changes. Designs, imports, catalogs, settings, assets and DataVue collections are read with size limits and bounds checks. Scoped reads reject links and junctions and re-check the opened file's real path.
- **Opening files.** On macOS and Linux, reference files and created PDFs open with the desktop's own opener (`open`, `xdg-open`), with the path passed as one argument and never through a shell. A `.gemcraft` file given on the command line (a double-click on the file) opens like **File › Open**, and only when there is no unsaved recovered design.
- **Installed copies.** The Windows installer puts the program in Program Files, which standard users cannot change. Settings and recovery go to each user's own profile, and outputs default to Documents. The portable ZIP keeps its earlier behaviour.
- **Not yet covered.** The Windows installer and executables are not code-signed, and the macOS app is ad-hoc signed and not notarized. The added Linux and macOS dependencies (GTK 3 bindings, Wayland and X11 clients) were not checked against the RustSec advisory database in this pass.

## 0.6.0-rc.1 changes

- Desktop MCP starts disabled. Enabling it creates a random Windows named-pipe endpoint restricted to the current logon and a separate random access key. Windows rejects remote pipe clients. Disconnecting or closing GemCraft closes the endpoint. The retired session-folder protocol has been removed.
- Desktop edits still require the current design revision, and each committed change is undoable. A connection allows the MCP client to read the active design. Share the connection code with the client you intend to use.
- The separate MCP session requires an explicit `--workspace` for file reads or writes. Saves, exports, PDFs and renders (1.0.2) are written only as new files directly inside the workspace, with an extension that matches the tool; existing files are never replaced. Desktop workflow edits in 1.0.2 send the edited design back through the same revision check and size limit as cuts. Catalog and workspace reads require regular disk files, reject links and junctions under the selected folder, and check the path on the opened Windows handle.
- Local catalog references must have a supported media extension and matching file signature. Catalog source links are restricted to the Gemology Project wiki. The installed viewer handles PDF and image contents.
- Native designs, imported designs, catalog files, settings, and assets have bounded reads. Designs support up to 2,048 authored facets and 64 undo steps. DataVue handles duplicate aliases without repeating the lookup work for every record.
- Removed the superseded M1 document engine and unified several file-loading paths. The native format and legacy imports continue through the current document engine.

## Dependency and verification scope

The locked Windows build graph was compared with the RustSec advisory database. None of the published advisory ranges in that snapshot applied to the 142 dependency names checked, including build and development dependencies. [RustSec Advisory Database](https://rustsec.org/advisories/)

The review covers GemCraft code, the packaged executables, and its locked Rust dependencies. Windows, GPU drivers, installed file viewers, and software already running in the user's Windows logon are separate trust boundaries. Windows accounts with administrative control can change the machine and its files.
