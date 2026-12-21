# M5.1 proportion editing — 0.5.0-m5.1.0

Use **Edit > Resize girdle…** or **Edit > Crown / pavilion tangent ratios…** outside a tier/meetpoint edit. These tools operate on committed tiers and show a draft in both the cutting viewport and detailed render. Nothing is committed until **Apply transform**; **Cancel** discards the draft. Applying clears the pending cut and makes one undo step. An unchanged preview adds no step. Saving the resulting design preserves its relationships and shared material; undo history remains session-only.

For a quick test, open **Examples/Optimizer Demo.gemcraft**. Resize its girdle to 3.116176877049387% and inspect the changes. Cancel, repeat and apply, then Undo. Try pavilion 95% with crown 100%, then crown 105% independently. Confirm that the original rough size, outline and integer indices remain fixed. Compare the cutting and detailed previews before applying.

## Girdle thickness

Thickness is 0.2–20 percent of the visible stone's X width, with its corresponding millimeter value reported. Crown and pavilion move equally apart or together about the existing girdle midpoint. Their shapes, facet angles, index teeth, outline and original rough stay fixed. This changes the finished stone's height and volume; it does not scale the rough or optimize light return.

## Tangent ratios

Each side has its own 50–200 percent control. At 100% the side is unchanged. A ratio multiplies the tangent of each sloped facet angle on that side, and recalculates linked depths around that side's girdle rim. The selected sloped tier is the angle reference for its side; otherwise the highest-angle sloped tier on that side is used. **Angle to** sets that reference angle and derives the matching ratio for the entire side. Tables and culets remain horizontal; the girdle stays fixed. This is a direct geometric edit, separate from the Manual and automatic optical optimizers.

Both tools provide a coarse slider and **Fine adjustment**, which narrows the slider to two percentage points either side of its anchor with 0.0001-percentage-point steps. Toggle Fine or type a value to set a new anchor. Typed numeric values retain full floating-point precision across the complete supported range; idle frames do not round them to the slider step or displayed angle precision. Invalid text clears the draft and disables Apply.

## Relationships and eligibility

The current exact mapper requires a valid authored convex design with a continuous vertical girdle and flat upper/lower rims, including both crown and pavilion. Preserved external geometry and unsupported topology are refused. **Inspect girdle eligibility…** opens the existing measured optimizer preparation tool when this requirement fails.

Stable facet identities, parent stages and vertex/edge references are preserved. Edge percentages and absolute edge distances are recalculated only when their old geometric target can be mapped exactly to the same referenced edge. Rough boundaries remain fixed; a relationship whose stage changes incompatibly or whose mapped target no longer lies on that edge causes a refusal. The original design is unchanged. Candidate geometry must reproduce the exact mapped vertices, remain closed, fit inside the original rough and retain valid tiers. There is no guessed relationship, tooth rounding or silent repair.

The review lists per-tier angles and depths using the word **to**, plus the number of changed meet positions. Scroll to inspect longer reports; Apply/Cancel remain below the scrolled content. Changing the source document or material makes a previous draft stale; rebuild it before applying.


Native verification on 17 November 2026 used the ZIP-extracted executable and packaged Optimizer Demo. Preview/Cancel/Apply, exact text input, pavilion fine dragging, independent side values, one-step Undo/Redo, Save As, maximize/restore and reopening with fresh history passed. An independent analytic readback of the saved files measured the requested girdle as 3.1161768770493916% (0.24929415016395134 mm) and the tangent ratios as 0.9512345678900002 / 1.0500000000000003. The native fixture has no explicit meetpoint links; linked-stage cases remain covered by the separate geometry tests. These checks do not measure displayed FPS or a general DPI/input-capture matrix. See M5_1_0_TEST_REPORT.json for exact scope and limits.
