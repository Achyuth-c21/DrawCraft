# DrawCraft toolbar icons

The SVG path geometry and stroke widths are extracted from the approved `Design/DrawCraft.figcraft` UI, centered in a 32-point square. The paired 1x and 2x alpha masks are pre-rasterized from those SVGs with round caps and joins. At runtime, egui tints the masks using the current theme, avoiding overlapping path edges and preserving the original silhouette. No external icon pack is used.

The triangle icon is original geometric artwork added for the shape picker, using the existing 1.65-point stroke and paired antialiased masks.

Menu icons are extracted from approved Hamburger menu nodes 2013, 2017, 2021, 2024, 2033 and 2037 using the same centered masks.

Group and Ungroup masks use the original approved, matched 26-point glyphs from `Design/Grouping - approved.figcraft` (nodes 83 and 85), centered in the existing 32-point alpha-mask format.

Library Trash artwork uses user-approved option B from `Design/Library Trash - draft.figcraft`, centered in the shared 32-point alpha mask.
