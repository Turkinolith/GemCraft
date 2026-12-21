# Wavelength-dependent dispersion rendering

Build 0.4.0-m4.8.0 adds wavelength-dependent refraction to the GPU optical renderer. Docked, expanded, live-cut and Manual Optimizer appearance previews, PNGs and optical GIFs all use the same production tracer. It does not change geometry or cutting relationships.

## Use it

Open Render settings using the gear below the dock. Choose material and edit B–G in the main Material strip. Expand **Dispersion / fire** below the studio-light controls for the renderer toggle, wavelength count and source presets. New sessions and Reset appearance start with the representative corundum preset: RI 1.766 and B–G 0.018.

- **Enable wavelength refraction** turns splitting on/off without forgetting the material's value. Zero dispersion uses the unchanged scalar fast path.
- **B–G dispersion** is `n(430.8 nm) − n(686.7 nm)`, independent of RI. RI is interpreted at the sodium D line, 589.3 nm. Custom RI and custom dispersion remain editable.
- **6 / 12 / 24 wavelengths** trade spectral detail for GPU work. Twelve is the default. Every spatial sample evaluates the entire fixed set; there is no random wavelength selection or accumulating colored speckle.
- **Spotlights for fire** is a lighting map of 320 tiny spotlights (each about 0.5° across) spread over elevations 12–76°, over a dim room, with the viewer's head blocking the zenith and a dark display background. Each spot is smaller than the angle a stone's dispersion spreads its colours over, so flashes stay coloured; broad illumination mixes the colors back together. **Broad studio source** restores the existing studio source shape.

Published representative B–G defaults are compiled for Quartz 0.013, Topaz 0.014, Spinel 0.020, Corundum 0.018, Diamond 0.044, Cubic Zirconia 0.066 and Moissanite 0.104. Source: [JTR's gemology text](https://jtr.org/us/en/books/certified-gemologist/optical-properties-of-gemstones). Other catalog entries explicitly start at zero until a supported value or a user-supplied value is available; this means unset in the preview, not a claim of zero physical dispersion. Selecting a material in the main strip supplies RI/dispersion and sourced SG, while preserving color/light. See SHARED_MATERIAL.md.

## Model and accuracy

The two-term Cauchy approximation is `n(lambda) = A + B/lambda²`, with lambda in micrometers. The entered D-line RI and B–G difference determine A and B exactly. Refraction direction, Fresnel reflection and the critical angle are evaluated separately at each sampled wavelength. Every escaping Fresnel lobe is summed deterministically, with the existing physical path-length absorption. Rays that remain trapped at the interface limit are still unresolved; their energy is not invented. The visible RI bounds (1–4 over 380–780 nm) and finite input checks prevent nonphysical custom combinations.

The current color model integrates 400–700 nm using overlapping positive RGB response bands, each normalized to unit weight. RGB source colors and RGB transmission coefficients are retained across their response bands. **This is a wavelength-dependent RGB-band approximation, not full CIE spectral colorimetry or measured illuminant/absorption spectra.** A two-point Cauchy fit is also an approximation to a real material's complete dispersion curve. Higher wavelength counts reduce sampling artifacts but cannot correct missing spectral measurements. Birefringence, pleochroism, inclusions, scattering, roughness and photographic/physical calibration remain outside this increment.

The distinction between dispersion and visible fire follows [GIA's discussion and B/G wavelengths](https://www.gia.edu/doc/Cutting-Diffraction-Gratings-to-Improve-Dispersion-Fire-in-Diamonds.pdf). Measured wavelength-dependent index curves, such as [Turri et al.'s diamond measurements](https://commons.erau.edu/publication/666/), are a future route beyond the current two-parameter approximation.

The first surface intersection and background miss are shared across wavelengths. Camera changes retain the last completed image while the next GPU image is in flight. More wavelengths increase ray work; spatial AA, resolution and interface limits remain separate controls. GPU benchmark numbers describe only their recorded fixture and do not establish displayed FPS for arbitrary designs.

## Profiles and analysis

New material JSON profiles save B–G alongside RI and color. Old JSON without this field loads with zero to preserve its old scalar appearance. Legacy XML's dispersion field is interpreted as a B–G approximation and retained verbatim in source metadata. A source zero remains zero: many bundled legacy entries contain placeholders, so choose the published render preset or enter a value explicitly. Lighting profiles retain the small-source map through the existing embedded-map format.

Tilt Performance, Light Path Viewer and automatic return/yield/motion-contrast scoring remain **D-line/achromatic diagnostics**. Their numerical meanings have not been silently changed. Manual/automatic suggestion appearance previews can show dispersion, while their existing diagnostic graphs/scores remain scalar. The automatic **Fire objective is still unavailable**: a dedicated, validated fire score is separate work from rendering visible dispersion. M5 acceptance and broader physical validation remain pending.
