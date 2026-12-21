# Interface terms and units

The main material strip spells out **Refractive index**, **Dispersion** and **Specific gravity**. Hover their labels or values for definitions. Compact optimizer captions also provide these definitions on hover.

- **RI — refractive index:** how strongly the stone bends light. The material's value is quoted at the sodium D line, 589.3 nanometers.
- **B–G — the dispersion interval:** refractive index at the G line (blue-violet, 430.8 nanometers) minus the index at the B line (red, 686.7 nanometers). This quantifies the difference in bending between those colors.
- **SG — specific gravity:** density relative to water, used to convert volume into estimated weight. The main strip spells it out; Override enables a custom value.
- **AA — antialiasing:** multiple samples per pixel to smooth edges and small details. Quality controls spell it out; the compact render counter has a hover definition.
- **ISO return:** the fraction returning toward the observer-facing hemisphere under uniform white illumination. **COS return:** the same return weighted by the cosine of its angle from the viewing direction. Analysis checkboxes and numerical summaries provide hover definitions.
- **ct — carat:** 0.2 grams, or 200 milligrams. Weight needs a known specific gravity; hover the weight control for its unit definition.
- **mm — millimeter:** one thousandth of a meter. **nm — nanometer:** one billionth of a meter. Wavelength definitions spell out nanometers; the cutting depth label explains millimeters on hover.
- **%W — percentage of gemstone width.** The girdle unit control explains this on hover.
- **Dimension ratios:** L = length, W = width, T = table width, U = an undocumented source quantity that remains unavailable, V = volume, P = pavilion height, C = crown height, H = total height. A/B means A divided by B; V/W³ means volume divided by width cubed. Hover ratio labels for the legend.

RGB means red, green and blue. GPU means graphics processing unit, or graphics processor; CPU means central processing unit. FPS means frames per second. TIR means total internal reflection. These terms do not introduce a change to the optical model.

Material identity, refractive index, dispersion, color and specific gravity now save in native version 4 `.gemcraft` files. Versions 1–3 remain readable and receive the documented default material when their files contain none. Rendering quality and lighting remain separate session/library settings.
