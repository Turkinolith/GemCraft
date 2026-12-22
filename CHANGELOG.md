# Changelog

## 1.0.3

- **MCP covers the whole design workflow.** Besides opening, cutting and saving, an AI assistant can now edit, delete and reorder tiers, frost facets, change design information, gear, rough size and material, read Size / Yield measurements and the cutting sequence, trace light paths, run Tilt Performance, the girdle symmetry check and optimizer readiness, optimize for light return, sparkle, fire or yield, use the Manual Optimizer and Scale / transform, and export, print PDFs or render PNGs. Every tool works on the MCP session or the open desktop design. See the [library and MCP guide](docs/DESIGN_LIBRARY_AND_MCP.md#tools).
- **New example: Round Brilliant Highlite** by Evan A. Williams, in quartz, under CC BY-SA.
- **Cutting Assistant tier codes.** A tier without a code in its name, such as a table named "T", no longer takes a code another tier already uses. The table is called T.
- The README now has screenshots of every tool.
- The offline guides and Help window describe only the tools GemCraft includes.

## 1.0.1

First public release.

- Installers: Windows MSI, Linux `.deb`, and a macOS `.dmg` build script, alongside the portable Windows zip and Linux tarball. See [installing GemCraft](docs/INSTALLING.md).
- Installed copies keep settings in your user profile and save outputs to Documents/GemCraft. Portable copies keep everything beside the program.
- `.gemcraft` designs open on double-click (Windows and Linux).
- Six interface themes, with Graphite as the default.
- Cutting Assistant: facet callouts with meetpoints ("cut to meetpoint of 1 (G1, index 96) and 5"), facet numbers on the stone, and paired transport buttons.
- Phone / tablet companion: follow and step the Cutting Assistant from any phone or tablet browser on your Wi-Fi, paired by QR code. See [the companion guide](docs/BENCH_COMPANION.md).
- The companion refuses DNS-rebinding requests and sends a strict content security policy. See [the security review](docs/RELEASE_SECURITY.md).
