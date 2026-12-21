# First facets

Start with New cube. Gear 96 and symmetry 4 are the baseline. Select Pavilion, angle 45.00 degrees and depth 5.0000 mm. Amber faces show the pending cut. The lap plane previews the selected index. Press CUT to commit the tier, then drag the design to orbit it. The detailed render mirrors a valid pending cut or tier edit. Moving the plane clear, resetting the preview or entering an invalid draft returns it to the committed stone.

Angle 0 is a table or culet; angle 90 is a girdle. Index marks are whole physical gear teeth. The final index and zero indicate the same direction. Symmetry must divide the gear count; incompatible choices explain the problem and block CUT. Drag the engraved index wheel under its fixed pointer. Quarter/half guides mark positions between the previous tier's cuts, not extra gear teeth.

Depth is perpendicular plane distance in millimeters; lower values cut deeper. Use the slider normally for coarse movement. Hold Shift while dragging for fine movement without jumping. The exact depth field remains available. Once a drag starts, keep holding the mouse button to continue outside the control or application window; release or a focus change ends it. Reset preview restores a noncutting plane; Undo/Redo affects committed geometry. New cube starts a separate design and protects unsaved changes.

# Dragging the index dial

Drag the top gear rim to reveal a rotating index dial in the shaded cutting viewport. Keep Cutting plane and Index guides enabled. The dial and engraved rim follow continuous mouse travel; cuts still select integer teeth. Numbers stay upright, with a strong active label and quieter symmetry markers. The hand is one straight segment rooted at the actual cutting-plane center, with a fixed selection end during the gesture. The ring turns beneath that selection end. It disappears on release or focus loss.

A local glow identifies an existing cut, quarter, halfway or three-quarter position of the latest useful tier. The callout names the actual selected index and its alignment, such as 1/2 between 96 and 24. Between-teeth reference crosses do not become selectable indices. Tier edits show their explicit facet positions rather than inventing an equal-symmetry pattern.

Labels are placed outside the projected stone where space exists. At extreme zoom, an opaque edge badge is used if the stone fills the viewport. The helper dial keeps a minimum visible ellipse height in front views so its upright numbers can be read; it is a display aid, not a physical dimension. The polished optical image has no added dial. Existing static top-view index guides return after the drag.

# Parametric editing

Select a tier and Edit tier. Edits affect the tier by default; Make facet independent enables asymmetric editing. Stored meetpoints drive depth when an angle changes. Explicit vertex/edge relationships propagate through the construction order. Missing or impossible relationships remain invalid until repaired or deleted. A parent deletion attempts reparenting to the immediate construction predecessor. Construction order and printed instruction order are distinct.

A vertex is a corner where facets meet. An edge is a line between two corners, and the meet can land anywhere along it. Face cut plane looks straight at the first tooth's facet plane. Cut profile looks across the plane. Hover a visible target to see the solved depth and any first-tooth alignment warning. Click to keep the meet or press Escape to stop picking. Use the edge presets or enter percent or millimeters from the A marker.

Use File for rough proportions, design information, reviewed transforms, native .gemcraft saving, imports, exports, PDF output, preferences and collections. Whole-gem scaling and angle optimization are separate operations. Import never invents geometric relationships. Preserve off-tooth planes or explicitly review a compatible gear/rounded conversion. Supported physical gear suggestions cap at 360.

Select a tier and open Tier actions to Frost tier or Polish tier. To change individual cut facets, choose Frost Facets in the shaded viewport and click each facet; every click switches it between polished and frosted, previewed in the shaded view and gem render. Apply finish changes them all as one undo step. Cancel or Escape leaves them unchanged. Frosting preserves the cut geometry, participates in undo, and carries through native saves, cutting instructions and the optical render.

# Optical inspection

The render dock's gear icon opens quality and lighting settings. Expand enlarges the optical view while retaining those settings controls. Camera movement is independent of design edits. The dock and expanded render show a pending cut or tier edit as you adjust it. Press CUT or APPLY to include the geometry in a saved design or geometry export. Render settings includes Background color, with Black/Grey shortcuts and a full color picker. The backdrop remains visible through the stone and the light footprint follows the light. Lighting profiles and image or animation exports retain the backdrop. Use the Material strip to choose a preset or set the refractive index, dispersion and color. Use render settings to adjust light azimuth, elevation, color and intensity.

The appearance renderer models absorption, Fresnel reflection, wavelength-dependent dispersion and a fixed frosted finish. Tilt Performance, Light Path Viewer and optimizer scores use polished planar surfaces. Birefringence, inclusions and settings remain outside the optical model.

# Tools and recovery

Check girdle symmetry is on demand. It measures repeated seam offsets and proposes reviewed integer-index/depth repairs while preserving angles first. It does not automatically repair purposeful asymmetry.

Tilt Performance evaluates return, window and head-shadow classifications over X/Y tilts. Manual Optimizer compares pavilion/crown adjustments with horizontal/vertical range bars. Light Path Viewer traces selected rays; Size/Yield estimates dimensions/mass with independent SG; Cutting Assistant follows instruction/facet order, with a numbered callout for each facet and the meetpoints it is cut to; **Phone / tablet…** shows it on a phone or tablet beside the machine. Tool previews and cancelled jobs leave committed geometry unchanged.

Native saves preserve relationships and keep a previous .bak. Undo history is session-only. Recovery uses the explicit portable-data folder. If this folder cannot be written, the app reports session-only limitations instead of silently using another profile location. Output filenames show their destination and never silently overwrite source imports. All features work without network access; Help is embedded in the executable.
