Current update (0.4.0-m4.9.0): the main Material strip is the shared authority for optical properties and SG. See SHARED_MATERIAL.md.

Current update (0.4.0-m4.8.0): render presets now supply RI plus supported B–G dispersion defaults. See [DISPERSION_RENDERING.md](DISPERSION_RENDERING.md) for values, unknown entries, RGB-band approximations and profile compatibility. New sessions use representative corundum. The historical scalar-only limitations below are superseded for the optical renderer; the analysis tools remain D-line diagnostics.

# Stone material and color — M3.1.2

Material selection supplies a representative scalar refractive index. Editing the RI switches to Custom RI. Material selection preserves stone color and lighting. No network access is required: the preset table is compiled into the app.

| Material | Preview RI | Published RI | Primary source |
|---|---:|---|---|
| Quartz | 1.549 | 1.544–1.553 | [GIA Amethyst](https://www.gia.edu/amethyst) |
| Beryl (emerald) | 1.580 | 1.577–1.583 | [GIA Emerald](https://www.gia.edu/emerald) |
| Topaz | 1.623 | 1.619–1.627 | [GIA Topaz](https://www.gia.edu/topaz) |
| Tourmaline | 1.634 | 1.624–1.644 | [GIA Tourmaline](https://www.gia.edu/tourmaline) |
| Peridot | 1.670 | 1.65–1.69 | [GIA Peridot](https://www.gia.edu/peridot) |
| Spinel | 1.718 | 1.718 | [GIA Spinel](https://www.gia.edu/spinel) |
| Corundum (ruby / sapphire) | 1.766 | 1.762–1.770 | [GIA Sapphire](https://www.gia.edu/sapphire) |
| Diamond | 2.420 | 2.42 | [GIA Diamond](https://www.gia.edu/diamond) |
| Fluorite | 1.435 | 1.43-1.44 | [Gem-A constants](https://gem-a.com/wp-content/uploads/2023/11/Gemmology-Diploma-Specifications.pdf) |
| Opal | 1.430 | 1.40-1.46 | Gem-A constants |
| Apatite | 1.635 | 1.63-1.64 | Gem-A constants |
| Dioptase | 1.681 | ordinary 1.652-1.658; extraordinary 1.704-1.710 | [MSA Handbook](https://www.handbookofmineralogy.org/pdfs/dioptase.pdf) |
| Tanzanite | 1.695 | 1.69-1.70 | Gem-A constants |
| Pyrope | 1.750 | 1.74-1.76 | Gem-A constants |
| Tsavorite | 1.740 | grossular family 1.73-1.75 | Gem-A constants |
| Hessonite | 1.740 | grossular family 1.73-1.75 | Gem-A constants |
| Rhodolite | 1.753 | 1.745-1.760 | [JTR gemology text](https://jtr.org/us/en/books/certified-gemologist/optical-properties-of-gemstones) |
| Zircon | 1.885 | 1.78-1.99 | Gem-A constants |
| Spessartine | 1.805 | 1.79-1.82 | Gem-A constants |
| Demantoid | 1.890 | approximately 1.89 | Gem-A constants |
| Cubic Zirconia | 2.170 | approximately 2.17 | Gem-A constants |
| Moissanite | 2.670 | 2.65-2.69 | Gem-A constants |
| Rutile | 2.753 | ordinary 2.605-2.613; extraordinary 2.899-2.901 | [MSA Handbook](https://www.handbookofmineralogy.org/pdfs/rutile.pdf) |

Original eight sources checked 6 November 2026; fifteen additions checked 16 November 2026. For a range, the preview uses its midpoint rounded to three decimals. Dioptase/rutile use the midpoint across the listed ordinary/extraordinary limits. Tsavorite and hessonite use the grossular family approximation. These choices are scalar approximations; ranges can vary substantially between actual stones. These values are not a mineral identification, a measurement of the user's stone, or simulation of birefringence/dispersion. Custom RI remains available from 1.000 to 3.000.

The same 23-entry catalog is available in Render settings and Manual Optimizer. It is separate from the Size/Yield **Material SG** list shown in the reference screenshot: SG is density, not refractive index. Main-strip presets now supply RI, supported B–G and sourced SG. They preserve stone color/light; both optimizers use the same shared material. See SHARED_MATERIAL.md.

Stone color is stored in sRGB. Convert each channel to linear transmission T and derive absorption coefficient `-ln(max(T, 1e-6)) / 10 mm`. This fixed convention gives a stable reference across designs while preserving Beer–Lambert dependence on actual path length. White gives zero absorption; black uses finite, strong absorption. Surface reflections remain Fresnel reflections of the light. The swatch therefore does not paint every facet the same color. No measured absorption spectra or pleochroism are claimed.

The studio source has a fixed 18-degree angular radius, fixed display multiplier/tone mapping. Only azimuth, elevation, color and intensity are user controls. Quality/sample/path-limit controls remain separate from lighting. Appearance and material choice remain session-only in this increment.

The settings gear is drawn as vector geometry below the lower-left preview, with a Render settings tooltip. As of M3.1.3, this single control remains available while expanded; the duplicate expanded-view footer is removed. Expand/Return remain above the render.

M3.2 removes the uncontrolled white hemisphere and constant backplate floor. The source and its projected inspection footprint supply illumination; zero intensity is black and reflected highlights follow the source color.
