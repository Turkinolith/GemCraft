# Changelog

## 1.0.1

- The saved-materials library starts empty. The main Material strip keeps GemCraft's sourced catalog presets, and you can still import material XML files with **Load library**.
- The Size / Yield calculator's stone list now uses the sourced specific gravities from GemCraft's material catalog.
- The import tests use a GCS sample written by GemCraft (`examples/write_gcs_fixture.rs`).
- Internal milestone and review notes are no longer included in the packaged docs.

## 1.0.0

- Installers: Windows MSI, Linux `.deb`, and a macOS `.dmg` build script, alongside the portable Windows zip and Linux tarball. See [installing GemCraft](docs/INSTALLING.md).
- Installed copies keep settings in your user profile and save outputs to Documents/GemCraft. Portable copies keep everything beside the program.
- `.gemcraft` designs open on double-click (Windows and Linux).
- Graphite is the default theme. Midnight Slate keeps the original look.
- Cutting Assistant: facet callouts with meetpoints ("cut to meetpoint of 1 (G1, index 96) and 5"), facet numbers on the stone, and paired transport buttons.
- Phone / tablet companion: follow and step the Cutting Assistant from any phone or tablet browser on your Wi-Fi, paired by QR code. See [the companion guide](docs/BENCH_COMPANION.md).
- Security review: the companion refuses DNS-rebinding requests and sends a strict content security policy. See [the security review](docs/RELEASE_SECURITY.md).
- New app icon.
