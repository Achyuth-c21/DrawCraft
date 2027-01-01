# DrawCraft branch-by-branch code review

Purpose: track verified findings from each historical feature branch until they are independently rechecked and resolved on the release baseline. Review only; this document does not approve implementation, merging or pushing.

## Tracking rules

- Keep stable finding IDs and original branch/commit. New reviews must recheck outstanding findings on the newly reviewed branch before logging new ones.
- Mark `OPEN`, `PARTIAL`, `FIXED`, or `NOT VERIFIED` **per branch**, with evidence and exact revision. A fix on a later branch does not change the historical result on its original branch.
- Distinguish external reviewer-reproduced bugs, source observations, and unmeasured performance hypotheses. The following findings come from the user's pasted AI review; they have not been independently reproduced by this ledger's author.
- Keep release baseline validation separate from historical branch reviews. Do not duplicate a previous finding under a new ID.
- Use an isolated worktree or Git object inspection: do not switch or modify the active performance checkout.

## Branch 01 — UI (`feat/01-ui`)

**Reviewed revision:** `1a3c67b` (commits `aeaaeee`, `9b0ecd3`, `1a3c67b`); parent `4e12517` (Rust workspace scaffolding). Source: user-pasted AI review, 2026-12-31. Reviewer reported using a detached temporary worktree. All locations below refer to that historical branch.

| ID | Reported severity | Finding | Branch 01 | Branch 02 | Branch 03 | Branch 04 | Branch 05 | Branch 06 | Branch 07 | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B-01 | Critical | Nonpositive toolbar scale / tiny viewport panic | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-02 | High | Missing accessible tool names, roles and states | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-03 | High | Invisible keyboard focus; dynamic shape-slot ID | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-04 | High | Hover-only shape picker; diagonal dismissal and layout | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-05 | Medium | Native UI visuals don't follow app theme | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-06 | Medium | Bottom panels clip/overlap at small viewport sizes | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-07 | Medium | Named Inter font families lack fallbacks | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-08 | Medium | Title may display only ellipsis | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B-09 | Low | Minimum width, contrast and stale theme tooltip | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

### Reported findings and evidence

- **B-01 — Tiny viewport crash.** `apps/drawcraft_app/src/main.rs:292–310,180,228–235,340,389`. Width <=48 produces zero/negative scale and invalid font metrics; exact 48 also risks NaN. Reviewer reproduced debug panics at widths 0, 40, 48. Verify the actual extent of release-mode failure separately. Proposed minimal fix: guard invalid/tiny viewport geometry at the layout source and skip invalid painting/interaction.
- **B-02 — Accessibility.** `main.rs:182–190,237–241,571–580`, `shape_picker.rs:96–100`. Custom interactions omit WidgetInfo roles/state, shape button label, disabled history buttons. Headless AccessKit audit reportedly showed unknown roles and no shape label/Undo/Redo. Add appropriate accessible role/label/state independently of tooltips; preserve disabled semantics.
- **B-03 — Focus and identity.** `main.rs:192–207,450–460`, `shape_picker.rs:101–112`. Tab altered focused ID but left reported output shapes identical; shape-name-derived ID changes when selected kind changes. Proposed stable slot ID and visible focus cue without redesign.
- **B-04 — Shape picker interaction.** `shape_picker.rs:58–127`, `main.rs:473–478`. Reported hover-only path excludes keyboard/touch, and diagonal motion to menu side crosses a gap (74 to 67 shapes). Popup geometry is unscaled and drawn below bottom panels. Verify keyboard access, diagonal motion, short-window layering and scaling. Preserve user's approved hover interaction and no extra chevron unless explicitly requested.
- **B-05 — Theme mismatch.** `main.rs:333–347,497–513,637–649`. Reviewer observed app light theme with egui dark visuals; native tooltip and clear pass may mismatch. Sync native theme/clear color with DrawCraft's existing palette.
- **B-06 — Small viewport clipping.** `main.rs:521–581,631`. Reported bottom panels clip at width 340 and overlap toolbar at 928×150. Recheck current min-window behavior, then compact or hide gracefully where necessary.
- **B-07 — Font fallback.** `main.rs:605–614,407,559`. Named Inter Medium/SemiBold family's fallback length was 1. Verify missing-glyph behavior and inherit existing fallback list while retaining Inter as primary.
- **B-08 — Title truncation.** `main.rs:25,284–289,389–419`. At width 1164, only 20pt of label width; reviewer reproduced bare ellipsis for Untitled. Keep a useful fragment or collapse the name panel.
- **B-09 — Polish.** `main.rs:30,631,101–126,497–499`. Minimum width 928pt affects high-DPI tiling; reported contrast ratios below suggested thresholds (secondary text 3.76–4.46:1 light; 4.11:1 dark; active border 2.80/2.51:1). Sun toggle still says Dark mode. Verify actual usability, avoid unapproved visual redesign.

### Other source observations / performance hypotheses

- **B01-P01** `icons.rs:23–25`: exclusive data lock on icon cache reads. Source observation, unmeasured impact; do not optimize without measurement. Icon texture cache itself reportedly bounded (46 masks).
- **B01-P02** `main.rs:245–270,407,559`: title truncation allocates and lays out prefixes in a loop, and some font/label allocation per frame. Source observation, unmeasured impact. Profile realistic filenames and resize first.
- **B01-P03** `main.rs:357–374`: grid line tessellation hypothesis, not benchmarked. Recheck later grid implementation before proposing optimization.
- **B01-P04** `icons.rs`: 2x masks may look soft at 3x DPI; no screenshots verified.
- **B01-M01**: Missing public-field docs / hardcoded layout values; evaluate actual maintenance benefit, avoid cosmetic churn.
- **B01-M02**: Workspace-wide Clippy failed on empty scaffold CLI stub (`E0601`); math unused dependencies were reported. Recheck later branches as those features are implemented. Direct app `wgpu` dependency reported unused; confirm later usage. Circle artwork vector vs other masks is a source observation, not itself a correctness defect.
- **B01-M03**: Key badges not implemented on the UI-only branch, documented as intentional stage scope. Confirm behavior when corresponding tools arrive, rather than classing missing future features as branch 01 bugs.

### Reviewer's reported verification

- `cargo fmt --check -p drawcraft_app` passed.
- `cargo clippy -p drawcraft_app --all-targets --message-format=short -j 2` passed.
- `cargo test -p drawcraft_app -j 2` passed 5 tests.
- `cargo clippy --workspace --all-targets --message-format=short -j 2` failed on scaffold CLI stub; two math dependency warnings reported.
- Temporary headless egui reproductions reported B-01 through B-08; B-09 calculations/source inspection. Icon mask and app PNG size checks passed. No live GPU/window screenshot or performance benchmarking.
- Treat B-01 as an important release check; accessibility/layout defects follow. Performance observations and remaining polish require proof on the current baseline.

## Branch 02 — Shapes (`feat/02-shapes`)

**Reviewed revision:** `c0881ee`. Commits `5b4687b`, `4495dcd`, `daca2cd`, `c0881ee`; merge base with branch 01 is `aeaaeee` (verified locally). Branch 02 diverged before `9b0ecd3` and `1a3c67b` of branch 01, so later branch reviews must establish ancestry rather than assume every previous branch is fully contained. Source: user-pasted AI review, 2026-12-31; reviewer reported using isolated detached worktree.

### Carry-forward from branch 01

All nine findings reported OPEN on `c0881ee`; updated the original table instead of duplicating IDs. B-01 through B-05 were reportedly reproduced in temporary tests; B-06 through B-09 are reported source observations on this revision. B-04's new popup input exclusion did not fix diagonal dismissal or keyboard access. Relevant B01-P/M source observations reportedly unchanged.

### New findings

| ID | Reported severity | Finding | Branch 02 | Branch 03 | Branch 04 | Branch 05 | Branch 06 | Branch 07 | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B02-01 | High | Tiny shape body swallowed by handle hit targets | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B02-02 | High | Sub-2pt pointer jitter creates specks | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B02-03 | High | Escape during active drag also deselects | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B02-04 | Medium | Shape-picker gap clicks leak; bottom controls dead gap; duplicate popup computation | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B02-05 | Medium | Drag cursor disappears over panels; remaining events dropped | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B02-06 | Medium | Handle color inferred from red channel; fractional-DPI raster UV stretch | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B02-07 | Low | Stale comments, unused dependency, limited adapter tests | OPEN | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |

- **B02-01 — Tiny shapes.** `crates/drawcraft_scene/src/transform.rs:8–9,69–78,97–100`; `drawcraft_engine/src/lib.rs:124–150`; `resize.rs:72–79,86–97`. Resize min 2×2, outer 7pt hit circles intercept move. Reviewer reproduced a 2×2 rect at (100,100) with click (100.7,101) and drag to (200,200); resize instead of move. Prioritize body movement when small, preserving intended exterior handle hit areas. Recheck later zoom-aware metrics first.
- **B02-02 — Accidental specks.** `drawcraft_scene/src/lib.rs:106–110`; `drawcraft_engine/src/lib.rs:94–102`; `drawcraft_app/src/main.rs:386–389`. A 0.5×0.5 pointer jitter reportedly creates a shape and changes tool to Select. Align creation threshold with valid geometry and confirm at different zoom levels.
- **B02-03 — Escape behavior.** `shape_canvas.rs:97–100` vs engine `lib.rs:194–200,276–293,394–412`. Reviewer reproduced Escape mid-move cancel plus deselection. Distinguish active gesture cancellation from idle deselection; confirm intended behavior with user before any change.
- **B02-04 — Hit-area boundaries.** `main.rs:351–370`; `shape_picker.rs:56–88,99`. Popup bridge excluded from blocked rect, bottom Zoom/History combined 335pt rect blocks transparent 12pt gap, occupied rect calculated twice. Reviewer reproduced bridge click deselecting existing selection. Share exact panel bounds between painting/input; preserve approved pointer behavior.
- **B02-05 — Gesture and event handling.** `shape_canvas.rs:69–71,137–155`. Source observations: pointer over panel suppresses drag cursor though active gesture continues; early return after finish skips later events in same frame. Verify batched event reproduction and active cursor before adjusting dispatch.
- **B02-06 — Handle color and raster UVs.** `drawcraft_render/src/lib.rs:134–136`; `shape_canvas.rs:161–164,208–213`. Reviewer reproduced red stroke giving near-black handle fill (23,23,23) on light canvas. Fractional-DPI UV stretch inferred from ceil pixel dimensions and full UV mapping; not visually reproduced. Use explicit background color and accurate raster mapping; recheck later vector handles separately.
- **B02-07 — Maintenance.** Reviewer reported stale rectangle/rotation comments, unused `parley` warning, and sparse UI adapter tests. Track once relevant later branches are reviewed, avoid cosmetic refactors without benefit.

### Performance findings

- **B02-P01** (source-confirmed): synchronous full-viewport rasterization and texture upload per changed pointer frame, historically `shape_canvas.rs:159–206`. Derived allocation ~41.5 MB and upload ~20.7 MB at 2880×1800; not measured in branch 02. **PARTIAL on current uncommitted perf/30-responsiveness**: separate simple-scene benchmark in ISSUES.md shows no canvas texture upload for measured selection/draft/pan/eraser scenarios. Mixed content remains unverified; the branch-by-branch status beyond 02 does not follow from the current preview.
- **B02-P02** (unverified): linear scans of shape vector for bounds/angle/hit testing. Benchmark representative high-object scenes before optimizing.

### Reviewer's reported verification

- Format checks for scene/engine/render/app passed; scoped Clippy passed with one unused `parley` manifest warning, no code lints/errors.
- Scoped tests passed 23/23 (app 6, engine 10, render 5, scene 2); temporary reproductions reported B-01..B-05 and B02-01..B02-04, B02-06 handle fill.
- No live GPU window or screenshot; fractional DPI visual and performance timing unverified.

## Branch 03 — Line and Arrow (`feat/03-line-and-arrow`)

**Reviewed revision:** `919830e`; parent `c0881ee` (branch 02), verified locally. Branch 01 merge base remains `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Reviewer reported temporary detached worktree and temporary reproduction test edits; active checkout independently verified unchanged except our pre-existing performance source files and Markdown logs. Branch 03 unchanged and temporary worktree removed.

### Carry-forward

All 16 earlier findings (B-01..B-09 and B02-01..B02-07) still reported OPEN on branch 03. Updated their original tables. All earlier P/M observations also reported unchanged. Specific developments:
- B02-01 continues for small area shapes; a related line-specific issue is B03-01.
- B02-02 remains for area shapes, while line/arrow geometry explicitly rejects lengths under 2pt.
- B02-03 and B02-05 now also affect vertex dragging.
- B02-06 handle fill heuristic duplicated into `segment_render.rs:37`; reviewer reproduced near-black handle center for red stroke. Fractional-DPI softness remains a hypothesis.

### New findings

| ID | Reported severity | Finding | Branch 03 | Branch 04 | Branch 05 | Branch 06 | Branch 07 | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B03-01 | High | Short segment midpoint handles overlap and prevent moving | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B03-02 | High | Double-click split misfires with jitter or near-miss first click | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B03-03 | Medium | Public Shape::contains ignores bent polyline vertices | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B03-04 | Low | Arrow miter extends beyond tip | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B03-05 | Low | Collinear intermediate vertices and missing integration tests | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B03-01 — Short paths.** `drawcraft_scene/src/segment.rs:20–43`, `drawcraft_render/src/segment_render.rs:44–57`, `drawcraft_engine/src/lib.rs:166–179`. Vertex-first 7pt hit circles cover midpoint and path at length <=14pt. Reviewer reproduced a 10pt line where midpoint split failed and midpoint dragging stretched endpoint instead of moving. Ensure visible midpoint is reachable, and short path remains movable without losing intentional vertex dragging; test zoom-aware handling in later branches.
- **B03-02 — Double-click conflict.** `shape_canvas.rs:130–140`, `path_edit.rs:20–26`, engine `lib.rs:287–309`. Vertex drag starts at 2pt while egui double-click tolerance is 6pt; a 3pt drift creates displaced bend. A first miss 5.5pt from line followed by close second click selects and immediately splits. Both reportedly reproduced. Require valid same-midpoint click sequence and distinguish drag from click without breaking bends.
- **B03-03 — Bent-path hit test API.** `drawcraft_scene/src/lib.rs:55–60,94–110`. Public Shape::contains tests phantom centerline when bent vertices live in scene; Scene::shape_at bypasses that helper for bent paths. Reviewer reproduced false positive at (50,45) and false negative at (50,70) on L-shaped line. Verify callers and use authoritative scene-aware hit test or restrict/document geometry-only API, no duplicated logic.
- **B03-04 — Arrow tip overhang.** `drawcraft_render/src/segment_render.rs:14–23`, render `lib.rs:32–35`. Miter join extends beyond endpoint (alpha 96 at x101 for x100 tip in reviewer test). Confirm intended stroke join/connector appearance before changing geometry.
- **B03-05 — Collinear bends/testing.** `path_edit.rs:19–36`, scene `lib.rs:130–182`, `shape_canvas.rs:130–163`. Intermediate collinear vertex remains editable after returning to straight line; verify whether removal is desirable rather than assuming this is a bug. Missing line/arrow integration tests reported.

### Performance observations

- **B03-P01**: per-hover/per-segment Vec<Point> allocation in `Engine::endpoint_handle_at` (engine lib.rs:282), `Scene::shape_at` (scene lib.rs:95), and renderer (lib.rs:52,93); source-confirmed, not profiled. Measure actual impact before changing ownership or introducing new caches.

### Reviewer's reported verification

- Scoped fmt passed; scoped Clippy passed with one unused parley manifest warning, zero code lints/errors.
- Scoped tests: 31/31 passed (app 6, engine 15, render 7, scene 3).
- Temporary isolated reproductions reported B02-06 duplicated fill, B03-01, B03-02, B03-03 and B03-04. No live GPU/window screenshot or representative timing measurement.

## Branch 04 — Freehand Pen (`feat/04-freehand-pen`)

**Reviewed revision:** `ef66e78`; parent `919830e` (branch 03), verified locally. Source: user-pasted AI review, 2026-12-31. Isolated temporary tests reported reverted and worktree removed.

### Carry-forward

All 21 earlier defect IDs reported OPEN; updated the original tables. B02-P01 is **PARTIAL on branch 04**: live Pen samples do not change the scene raster revision; direct live vector pen preview avoids full-canvas uploads. Other shape drafts and transform drags (including committed pen) still cause updates. Existing test verified 1,000 pen samples without revision changes; transform drag revision changes were reproduced in temporary test. No timing benchmark on this historical branch. All other earlier P/M observations reported unchanged.
- B02-01 now also affects thin pen strokes (B04-01); B02-02 remains for area shapes, while pen tiny press is explicitly canceled (B04-03).
- B02-05 early return now also affects tiny Pen click-to-exit; B02-06 render handle color issue also affects selected Pen strokes.
- B03-03 extends to Pen: reporter reproduced Shape::contains false while Scene::shape_at finds the pen at the same point; context-aware hit testing is the actual scene path.

### New findings

| ID | Reported severity | Finding | Branch 04 | Branch 05 | Branch 06 | Branch 07 | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B04-01 | High | Thin straight Pen strokes cannot move-drag | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B04-02 | High | Sub-f32 sample duplicates can produce NaN mesh; live/saved join mismatch | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B04-03 | Low | Desktop cannot draw tap-dots by design; scene supports dots | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B04-04 | Low | Live overlay test does not cover actual pen preview | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B04-01 — Thin Pen movement.** `drawcraft_scene/src/pen.rs:25–28`, `transform.rs:53–55,97–129`, engine `lib.rs:213–220`. Horizontal pen stroke bounds are only 2pt tall, inflated selection box height 10pt, 5pt edge hit circles cover ink. Reviewer verified pressing center (150,100) grabs Top; horizontal drag has zero translation and vertical drag flips/stretches 2pt→38pt. Vertical stroke similarly grabs Left. Shared root cause with B02-01 (handle priority), verify current zoom-aware metrics rather than separate special-case fixes.
- **B04-02 — Degenerate live mesh.** `drawcraft_engine/src/pen.rs:20–25`, `shape_canvas.rs:257–274`, `pen_render.rs:30–35`, epaint tessellator 400–416. Exact f64 dedup doesn't eliminate distinct points that collapse when projected to f32; 3 identical screen points produced 8 NaN vertices in temporary headless test. Reviewer explicitly notes this is proven for high-precision f64 callers/offset transforms, not ordinary branch-04 f32 input at origin zero. Live vs saved miter/round joins and transparent cap blending also differ; reported acute/hairpin extent measurements. Validate projected consecutive points before tessellation, avoid indiscriminate loss of meaningful stylus detail; check current shared painter.
- **B04-03 — Tap-dot behavior.** `shape_canvas.rs:85–100` vs scene `pen.rs:12–43`, render `pen_render.rs:17–23`. Reviewer reproduced <2pt-radius U-turn canceled, switches to Select. User previously intentionally requested click-to-exit Pen; not an automatic defect or permission to change. Document intentional difference, revisit only if user changes requirement.
- **B04-04 — Missing live preview coverage.** `pen_render.rs:48–77`, render lib.rs:81,127–134, app `shape_canvas.rs:318–337`. Existing test compared CPU Preview::Pen and saved CPU raster, not actual egui live path. Test actual UI events/geometry and cancel/focus loss; recheck later tests.

### Other performance observations

- **B04-P01**: unbounded unique sample retention, allocation/re-tessellation of entire live stroke per frame, linear PenStroke::contains without bounding-box pre-rejection; source-confirmed, no timing at high sample counts. Measure realistic long strokes first. No arbitrary cap or destructive simplification requested.

### Reviewer's reported verification

- Scoped format passed; scoped Clippy passed with one unused `parley` manifest warning; 37/37 scoped tests passed (app 7, engine 18, render 8, scene 4).
- Five temporary reproduction tests passed on isolated worktree: B04-01, B03-03 extension, B02-P01 committed Pen transform, B04-02 sub-f32 NaN and stroke parity, B04-03 tiny stroke behavior. No GPU/window screenshot; no full workspace Clippy with scaffold CLI; no dense-pen timing.

## Branch 05 — Text Tool (`feat/05-text-tool`)

**Reviewed revision:** `9d3df72`; parent `ef66e78` (branch 04), verified locally. Branch 01 merge base remains `aeaaeee` per reviewer. Source: user-pasted AI review, 2026-12-31; isolated detached worktree, temporary reproduction tests reportedly reverted and removed. Active performance checkout unchanged apart from existing changes/logs.

### Carry-forward

24 of 25 prior defect IDs reported OPEN; **B02-07 PARTIAL**: Parley is now used and UI adapter tests added, but stale "three shapes" comments remain and a new test lint was introduced. Updated original tables. B02-06 red-channel fill heuristic now also duplicated in text_editor.rs:150. B02-P01 remains **PARTIAL**: live text keystrokes preserve revision/raster key; opening/closing the editor invalidates once, committed text transforms still reshape, extract outlines, rasterize and upload the scene per drag event. Other previous P/M observations reported unchanged. Earlier historical findings are not assumed present on the current release baseline.

### New findings

| ID | Reported severity | Finding | Branch 05 | Branch 06 | Branch 07 | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B05-01 | High | Unchanged text edit loses selection and prevents handle transforms | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B05-02 | High | Live editor wrapping/scaling/rotation diverge from committed layout | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |
| B05-03 | High | Shared text widget ID leaks undo history across text objects | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B05-04 | Medium | Closing text editor blanks text for one frame | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B05-05 | Low | Live vs committed font fallback; non-outline glyph limitations; test lint | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B05-01 — No-op edit selection.** `apps/drawcraft_app/src/shape_canvas.rs:78,87–106`, engine `lib.rs:100–108`, scene `lib.rs:147–172`. Opening existing text clears selection; unchanged set_text returns false before selection is restored. Reviewer reproduced Ctrl+Enter leaving no selection and dragging corner (+60,+40) leaving original bounds unchanged. Restore selection even on no-op edits without falsely changing scene content or adding undo records; handle batched press/move events.
- **B05-02 — Editor layout mismatch.** `text_editor.rs:38–48,98–189`, `drawcraft_render/src/text_render.rs:46`. Reviewer reproduced right-edge live wrap 142pt tall vs committed 24pt; 0.35x text editor 159.5×35pt vs 52.5×8.4pt selection; 90° rotated length edit shifts center +95.8pt. Reconcile wrapping and font scaling with committed layout and preserve correct rotated anchor; respect later text layout decisions rather than impose unwrapped text.
- **B05-03 — Cross-object undo leak.** `text_editor.rs:113` uses fixed "canvas-text-edit" egui ID, retaining per-widget cursor/undo state. Reviewer reproduced new empty Text 2 receiving Text 1's "SecretFirst" via Ctrl+Z then committing. Isolate edit-session state and test new/existing text, undo/redo and keyboard focus.
- **B05-04 — Missing edit-close frame.** `main.rs:414–416`, `shape_canvas.rs:83–111,284–307`. Canvas paints with hidden_text before commit/cancel; editor paint skipped and next frame requested. Temporary tests reproduce blank frame on new commit and existing cancel. Process state transitions before scene paint while preserving input routing.
- **B05-05 — Font fallback/glyph coverage.** `main.rs:665–695`, `text_render.rs:23–48,126–140,186`. Live egui fallback differs from system Parley fallback; reviewer measured committed "Hello తెలుగు" with ink; actual live Telugu tofu not visually verified. Outline-only glyph rendering may skip bitmap/color-only fonts, host emoji rendered an outline (invisibility hypothetical on other hosts). Tab fallback glyph observed. One test lint chunks_exact(4) -> as_chunks. Check actual fonts and rendering, prioritize Telugu if relevant; no redesign or arbitrary new dependencies.

### Performance observations

- **B05-P01:** source-confirmed three layouts per live editor frame, including idle text cloning and Parley shaping; committed text re-shapes and extracts outlines on full-scene raster. No timings on this historical branch; measure realistic scenes before changing caching or layout. B02-P01 above remains partial.

### Reviewer's reported verification

- Scoped fmt and Clippy passed, one new test-code lint; previous unused parley warning resolved. Scoped tests **41/41** (app 9, engine 19, render 9, scene 4).
- Six temporary tests passed for B05-01 through B05-04, B02-P01 typing revision and B05-05 glyph measurements. Reverted and clean checks repeated. No live GPU/window visual check, workspace-wide Clippy or timing measurements.
- Reviewer flags B05-01..04 as release blockers; B05-05 and B05-P01 need separate prioritization and evidence. Confirm all on the current baseline before implementation.

## Branch 06 — Image Import (`feat/06-image-import`)

**Reviewed revision:** `091ea9d`; parent `9d3df72` (branch 05), verified locally. Branch 01 merge base reportedly remains `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Temporary detached worktree removed, no source modifications to active checkout.

### Carry-forward

29 prior IDs reported OPEN, B02-07 remains PARTIAL (Parley used, new tests; stale comments and test lint remain). Updated original tables. B02-06 handle-fill heuristic now duplicated a fourth time in image_overlay.rs, UV rounding remains source-only. **B02-P01 remains PARTIAL, improved for images:** reviewer reports existing image_drag_reuses_gpu_textures test shows zero full-scene raster rebuilds or texture uploads during 100 selected-image drag frames. Live pen/text editing also avoid repeated uploads; other committed transforms and drafts still rasterize historically. Other prior P/M observations reported unchanged.

### New findings

| ID | Reported severity | Finding | Branch 06 | Branch 07 | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B06-01 | High | Zero-size viewport drops import; ultra-thin images cannot move | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B06-02 | Medium | SVG scale overflow/aspect distortion and extension-based dispatch | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B06-03 | Medium | Async image import conflicts with text editing; dialog lifecycle | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |
| B06-04 | Low | Layer texture recreation, repeated handle color heuristic, format limits | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |

- **B06-01 — Placement and thin image movement.** `apps/drawcraft_app/src/image_import.rs:49–61`, `main.rs:356–365`, `shape_canvas.rs:35–42`. Reviewer reproduced 0×0 screen placement returning zero bounds, silently dropping decoded image; 8000×20 banner on 800×600 viewport becomes 480×1.2pt, center grabs Top edge, horizontal drag fails. Defer or safely place import when viewport valid; share root-cause fix for B02-01/B04-01 instead of distorting aspect.
- **B06-02 — SVG decoding.** `crates/drawcraft_render/src/image_import.rs:47–53,78–106`. Verified 16384×1 SVG rendered as 8192×1 with anisotropic scale, 1e20×1e20 produces 1×1 raster due f32 area overflow, extensionless SVG rejected. Compute dimensions robustly, preserve uniform scale or reject impossible raster, investigate content detection without expanding unsupported formats.
- **B06-03 — Async import/edit conflict.** `main.rs:356–365`, `shape_canvas.rs:35–42,303`, app `image_import.rs:16–34,64–72`. Source-confirmed async image placement selects new image while active text editor remains, editor dismissal can deselect image; unparented dialog/lost-focus and macOS main-thread concerns not executed. Verify Linux portal behavior and preserve text state; macOS deferred.
- **B06-04 — Texture and format details.** `image_overlay.rs:92–105,158`, render `image_import.rs:12–15,50–68`. Reviewer reproduced 1px viewport resize causing two newly allocated layer textures and two frees; duplicated B02-06 fill choice. Extensionless TGA unsupported by magic sniff, DDS decoder limited, EXR allocation constraint narrower than advertised formats. Reuse textures only where useful, preserve visual behavior; document actual formats rather than claim all variants supported.

### Performance observations

- **B06-P01** (measured on historical revision): SVG import reloads system font DB for each decode, even textless. Five 90-byte SVG decodes took 140.21ms (28ms each). Profile realistic imports before changing shared font handling.
- **B06-P02** (source-derived, no measured peak RAM/VRAM): post-decode RGBA conversion allocates outside 128MiB decoder budget, 8192×4096 RGB8 + RGBA8 could require 224MiB; selected image upload and scene copy also duplicate data, resize rasterizes below/above layers. Reviewer verified large RGBA PNG decodes and 96MiB BMP rejected by 64MiB file limit. Do not assume those are arbitrary product limits to retain or remove; evaluate safe scaling/resource handling on release baseline.

### Reviewer's reported verification

- Scoped fmt and Clippy passed with existing text_render.rs test lint. Scoped tests **50/50** (app 12, engine 20, render 13, scene 5). Four isolated temporary reproduction/measurement tests passed: zero viewport/banner, SVG distortion/overflow/extensionless, layer recreation and raster formats, font scan timing. Temporary tests reverted and worktree removed. No live GPU/portal/macOS test or workspace-wide Clippy.
- Reviewer flags B06-01..03 as release blockers; B06-04 and B06-P01/P02 optional/profiling. Linux-only scope retained; latest baseline not assumed verified.

## Branch 07 — Line and Arrow Performance (`feat/07-line-arrow-performance`)

**Reviewed revision:** `f8c1c30`; parent `091ea9d` (branch 06). Reviewer reports merge base with branch 01 remains `aeaaeee`, 6 files +255/-62, image overlay generalized into interaction overlay. Source: user-pasted AI review, 2026-12-31. Isolated worktree removed after temporary reproductions and clean checks.

### Carry-forward

33 prior defect IDs remain OPEN and B02-07 remains PARTIAL; updated original tables. B02-06 handle-fill duplication now a fifth instance, B06-04 layer recreation extended to selected paths (2 sets/2 frees on one-pixel viewport resize). B03-01 still has short segment handle conflict; reviewer also observed tiny floating-point restore/round-trip drift, not itself a demonstrated user-facing defect. B03-04 CPU miter overhang still present; B04-04 parity-test gap recurs in segment rendering. **B02-P01 PARTIAL, improved for line/arrow:** selected line/arrow moves, vertex/midpoint reshaping, live draft drag and drag cancel retain interaction layer revision. Tests report zero full-canvas uploads per drag sample, while begin/cancel/tap still rebuild (B07-02); area drafts/transforms and committed Pen/Text transforms still rasterize historically. B03-P01 extends to per-frame segment vector allocation; timing unmeasured. Other P/M items unchanged. Do not conflate with uncommitted current performance fix.

### New findings

| ID | Reported severity | Finding | Branch 07 | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B07-01 | Medium | Live segment joins/blending diverge from committed rendering | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B07-02 | Medium | Start/cancel/tap of line or arrow rebuilds unchanged raster | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | NOT VERIFIED |
| B07-03 | Low | Missing lifecycle and parity integration tests; per-frame allocations | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B07-01 — Render parity.** `interaction_overlay.rs:139–165`, `shape_canvas.rs:403`, `drawcraft_render/src/lib.rs:89–92,137–149`, `segment_render.rs:7–25`. Reviewer measured acute bend committed CPU coverage through x=102, selected egui mesh x=101.77. Arrow emitted two overlapping strokes (44 triangles); opacity double-blend is latent with branch-07 opaque theme colors. Existing test covers CPU preview not actual desktop vector path. Align stroke geometry/join and verify selected/live/committed appearance; avoid assuming later style handling is unchanged.
- **B07-02 — Unnecessary transition redraw.** Engine `lib.rs:162–169,197–198,221–223`, canvas `shape_canvas.rs:12–16,315–334`. Reproduced 800×600 with one existing rectangle: arrow begin 1 upload, move 0, cancel 1; under-2pt tap begin 1, finish 1; Pen begin/cancel zero. Revision bumps and live_segment key toggle both invalidate unchanged scene. Preserve correct redraw for actual changed objects and selection; do not weaken cache tests, check current simple and mixed render paths.
- **B07-03 — Coverage and allocations.** `interaction_overlay.rs:74–135,149–163,344–380`, `shape_canvas.rs:595–630`. Temporary mid-stack test with rectangle-arrow-rectangle reported no stale ordering or leak: select 2 sets/0 frees, 20 drag frames zero uploads, cancel 0/0, deselect 1 set/2 frees; resize 2/2. Existing suite did not cover these transitions or parity. Per-selected-frame Vec<Point>, Vec<Pos2>, wing allocations and 2 scene raster passes on selection are source observations; no measured timing, profile before pooling.

### Reviewer's reported verification

- Scoped fmt and Clippy passed, one existing text_render.rs:186 test lint. **52/52** scoped tests (app 14, engine 20, render 13, scene 5).
- Three temporary tests passed for B07-01 geometry, B07-02 upload counts and B07-03 lifecycle. Temporary edits reverted; clean checks repeated. No live GPU/windowed frame timing or screenshot, no workspace-wide Clippy.
- Reviewer recommends B07-02 performance cleanup and B07-01 parity before translucent strokes, B07-03 optional coverage. No new hard crashes reported; historical baseline still requires separate verification.

## Branch 08 — Tables (`feat/08-tables`)

**Reviewed revision:** `29afbdd`; parent `f8c1c30` (branch 07). Reviewer reports 11 files +1702/-65; branch 01 merge base remains `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Temporary isolated tests reverted and worktree removed.

### Carry-forward

36 prior defect IDs remain OPEN, B02-07 remains PARTIAL (more table tests, stale comments and text_render test lint remain). Original tables updated; no resolution claimed. B02-03 Escape cancellation/deselection affects table gestures; B05-02 and B05-04 related editor issues extend to tables; table editor uses distinct cell IDs rather than shared standalone text ID, but same-cell reopen undo needs testing. B01-M03 undo/redo intentionally disabled on this historical branch. **B02-P01 remains PARTIAL:** prior live pen/typing and selected image/segment drag fast paths retained, but 5 cell edits and 5 divider drag steps each caused 5 full-canvas uploads in temporary tests. No frame-time measurements. Other prior P/M observations unchanged.

### New findings

| ID | Reported severity | Finding | Branch 08 | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B08-01 | High | Rotated-cell editor misaligns and dismisses on interior clicks | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B08-02 | High | Outer table resize flips past anchor and slides table | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B08-03 | Medium | Blank close frame and divider press through UI panels | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B08-04 | Low | Degenerate placement, stale public cell geometry and coverage gaps | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B08-01 — Rotated cell editing.** `table_editor.rs:34–46,54–60,86–100`, scene `table.rs:323–337`, render `table_render.rs:45,83`. Rotates cell center only; upright editor bounds do not match rotated cell. Reproduced 90° 225.8×35pt cell, interior click 15pt inside vertical end closes editor. Use consistent edit presentation and hit-test actual rotated cell, verify intentional later table rotation handling.
- **B08-02 — Resize anchor.** `drawcraft_engine/src/table_edit.rs:88–115`, `resize.rs:20–82`. Original handle side used after pointer crosses stationary side, then min dimension clamp anchors wrong end. Verified 3×3 original (200,200)–(440,305), bottom-right dragged left past anchor gives x=166..250, losing x=200. Non-flipped 45° rotated clamp showed zero drift. Preserve stationary local anchor, check flipped and clamped behavior without inventing UX.
- **B08-03 — Edit close and covered divider.** `main.rs:442–448`, `shape_canvas.rs:103–130,459`. Verified initially 397 cell ink pixels, editor hides them, commit emits zero text and leaves hidden-cell texture until next frame. Divider press inside occupied toolbar rect starts hidden table drag, width 240→290. Process edit transitions before paint and respect shared occupied UI hit bounds; related B05-04.
- **B08-04 — Placement and invariants.** Engine `lib.rs:252–264`, scene `lib.rs:150–167`, `table.rs:120–132,358–389`. Horizontal 120pt zero-height drag silently drops table (tap creates default table). Public Scene::set_cell bypasses reflow/geometry updates; future callers may clip long text (source observation). Outer edge hit overlap partly intentional per architecture; same-cell Escape reopen undo state and dense/edge tests not reproduced. Preserve intended table behavior and ensure authoritative measured editing path.

### Performance observations

- **B08-P01** (source-derived, unmeasured): overflowing cell allocates whole-viewport tiny-skia Mask (~5.18 MB at 2880×1800); floating-point differences can trigger clip. Table editor and drag clone cells (up to 2,500 in historical revision); cell_at linear scans and re-sums tracks. Profile realistic tables before optimizing. Reviewer found no significant mismatch for tested trailing newline/wrap: Parley 53.95×48 vs egui 53.94×48; narrow 42pt wrap 41.71×216 vs 41.22×216. Don't misclassify as discrepancy.

### Reviewer's reported verification

- Scoped fmt and Clippy passed with 1 preexisting test lint at text_render.rs:208. Scoped tests **61/61** (app 18, engine 20, render 15, scene 8).
- Five temporary tests passed for rotated editing, flipped resize, blank frame and covered divider, degenerate drag and upload counts, text parity and rotated clamp. Removed worktree after clean re-run. No live GPU/clipboard test or frame-time profiling; no workspace-wide Clippy.
- Reviewer flags B08-01..03 as blockers, B08-04 and B08-P01 optional/recheck. Historical branch does not establish latest baseline status.

## Branch 09 — Eraser (`feat/09-eraser`)

**Reviewed revision:** `ce4aaa6`; parent `29afbdd` (branch 08), reviewer reports 8 files +469/-16, branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Temporary detached tests reverted and worktree removed.

### Carry-forward and verified behavior

40 previous defects remain OPEN, B02-07 PARTIAL; original tables updated. B02-03 persists in selection cancellation (eraser Escape only cancels erasing). B02-05 persists in other gestures; eraser pauses anchor on pointer event inside a panel, but jumping across panels remains B09-01. Prior P/M observations unchanged except B02-P01 and B04-P01 now extend to eraser: 5 newly marked shapes -> 5 full-canvas uploads; re-cross marked or empty canvas -> zero; Escape cancel and finish -> one each. B04-P01's unbounded linear pen hit test multiplies sweep cost. Separate later perf/30-responsiveness benchmark and user-tested eraser improvement are not historical fixes.

Reviewer verified non-destructive preview; release removes marked IDs, Escape/focus loss/tool exit restore objects, and fade reduces pixel alpha across all nine then-existing shape kinds (rectangle, triangle, circle, line, arrow, pen, text, image, table). Payload maps cleaned up when erased; clicks beginning inside occupied region do not start a sweep. No global undo feature required at this milestone.

### New findings

| ID | Reported severity | Finding | Branch 09 | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B09-01 | Medium | Cursor contact mismatches point hit; thin objects missed; fast jump erases behind panel | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B09-02 | Low | Missing cancellation/mixed-kind UI tests; selection stays until eraser press | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B09-01 — Sweep accuracy.** `shape_canvas.rs:253–256,291–300`, engine `eraser.rs:47–72,106–110`. 10pt visible radius but zero-radius center hit; discrete 2pt samples with max 4096 steps miss thin objects. Verified ring overlapping rectangle/arrow marks zero, 480×1.2pt banner between samples marks zero, one motion skipping occupied toolbar marks covered rectangle. Align visual and actual contact geometry, robust continuous sweep and split/clip against occupied regions; confirm approved whole-object/hover behavior and later zoom rules.
- **B09-02 — UI lifecycle coverage.** `shape_canvas.rs:230–244,510–522,979–1047`, `eraser.rs:38`. Original test only four axis-aligned rectangles; temporary Escape/focus tests succeeded and multi-kind fades validated. Entering tool leaves prior selection until begin_erase; same historical behavior as other tools, verify user intent before changing.

### Performance observations

- **B09-P01** (measured debug headless): 800pt sweep, 400 interpolation steps, 200 pen strokes×200 points, 590.65ms CPU. Slow scaling from repeated shape_at and segment tests; B04-P01 missing bounds pre-rejection and B03-P01 allocations compound. Separately verified full-scene uploads per newly marked ID. No release build FPS measurement. Current simple-shape vector eraser preview is independently improved, dense pen hit testing not thereby established fixed.

### Reviewer's reported verification

- Scoped fmt and Clippy passed (existing text_render.rs:208 test warning); scoped tests **65/65** (app 19, engine 22, render 16, scene 8).
- Three isolated temporary tests passed: contact/sampling/panel crossing, uploads and Escape/focus, all-kind fade and dense-pen debug timing. Clean checks repeated, worktree removed. No live GPU, screenshot, release profiling, workspace-wide Clippy or latest baseline validation.
- Reviewer recommends B09-01 before release, B09-02 and performance profiling optional pending latest baseline.

## Branch 10 — Laser (`feat/10-laser`)

**Reviewed revision:** `9986b41`; parent `ce4aaa6` (branch 09), reviewer reports 4 files +239/-2, branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Isolated temporary tests reverted and worktree removed.

### Carry-forward

42 prior defect IDs remain OPEN and B02-07 remains PARTIAL. Original tables updated. B09-01 panel crossing gap recurs in laser (B10-01). **B02-P01 remains PARTIAL**: new laser produces zero canvas texture uploads in press and ten drag frames, with no scene or engine revision changes. Prior raster transitions still present. Other earlier P/M observations unchanged.

### New findings

| ID | Reported severity | Finding | Branch 10 | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B10-01 | Medium | Fast pointer sweep connects laser trail behind panels | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B10-02 | Low | Sub-pixel jitter exhausts bounded sample buffer; overlap and test gaps | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B10-01 — Panel crossing.** `apps/drawcraft_app/src/laser.rs:58–61`. Endpoint-only allowed check misses jump across occupied rect if both points lie on open canvas. Verified one jump (230,35)→(420,35) across rect [250..400,0..60] leaves connected=true, emitting full-length strokes behind panel. Break/clip trail segments at UI region; related B09-01 without document mutation.
- **B10-02 — Jitter and lifecycle coverage.** `laser.rs:7,102–115,127–138,152–196`, `shape_canvas.rs:221–244`. Reviewer synthetic 1200 × 0.01pt movements capped at 1024 samples, dropped 176 before expected 0.85s fade; 4097 shape primitives, 32841 triangles, 6.30ms debug CPU tessellation (not GPU FPS or release timing). Vertex dots/three translucent strokes overlap at joints, source-confirmed. Bound already prevents unbounded memory growth. Consider spatial thinning/batching only with measured need and faithful trail; add app-path tests for tool exit, focus loss, cancellation and no scene writes.

### Verified behavior and test evidence

- Reviewer verified no scene, selection, revision or raster changes; laser state transient; repaint returns idle after 0.85s fade, Escape, tool switch or focus loss. Screen-space points appropriate before camera/zoom milestone; later behavior needs review.
- Scoped fmt and Clippy passed with existing text_render.rs:208 test lint. **66/66** tests passed (app 20, engine 22, render 16, scene 8). Two temporary tests passed for isolation, fade, repaint and panel jump/sample cap/tessellation cost. Reverted tests, clean re-run, worktree removed. No live GPU, multi-hour run, release frame timing, workspace-wide Clippy or current release baseline verification.
- No new hard blockers/data-integrity hazards; reviewer recommends B10-01 shared panel crossing fix alongside B09-01. B10-02 optional polish.

## Branch 11 — Undo and Redo (`feat/11-undo-redo`)

**Reviewed revision:** `a16e13a`; parent `9986b41` (branch 10), 10 files +396/-12; branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Isolated tests reverted and worktree removed.

### Carry-forward

43 prior defects OPEN; B02-07 remains PARTIAL, **B06-03 now PARTIAL**: shape_canvas.rs:45–60 closes and commits active text/table editor before image insertion; dialog parenting/focus/macOS concerns remain unverified. No fully resolved prior defects. B01-M03 now PARTIAL: Undo/Redo buttons and Ctrl/Command+Z, Shift+Z, Y implemented, single-key tool shortcuts remain unwired. B02-P01 remains PARTIAL: history restore bumps revision once, clears selection; no spurious uploads on canceled/no-op actions. B02-07 gains five history tests, but stale comments and text_render.rs:208 lint persist. Other P/M observations unchanged; shared text widget undo B05-03 remains distinct from document history.

### New findings

| ID | Reported severity | Finding | Branch 11 | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B11-01 | High | History button press prematurely commits editor draft and destroys redo | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B11-02 | Medium | Unfinished table-edit transaction spans unrelated edits; reused table cell widget IDs | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B11-03 | Low | Eager scene clones on non-mutating selection/rejected shapes; missing UI history tests | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B11-01 — Undo/redo dispatch.** `main.rs:462–475,721`, `text_editor.rs:86–92`, `table_editor.rs:55–60`, `shape_canvas.rs:94–106`, engine `history.rs:24`. Editor commits outside click on press, before history button handles release. Verified headless: with text "One" undone, clicking Redo while typing "Draft" clears redo on press, leaves rectangle + Draft instead. Undo click commits "TempDraft" then undoes it; unintended draft enters redo. Route history interaction before ordinary outside-click so action decides commit/cancel. Text button reproduced; cell behavior inferred from shared ordering. Reviewer marks high blocker.
- **B11-02 — Transaction and identity boundaries.** `history.rs:48–59,87–92`, `lib.rs:128–145,161–177,190–243`, `eraser.rs:12–44`, `table_editor.rs:70–75`. Verified engine sequence: begin cell edit, edit Step1, add unrelated text Note, edit Step2, finish; single undo erroneously removes Note and both cell edits. Finalize pending transaction before unrelated mutations. Secondary source observation: undo restores next_id, so reused table ID can retain old cell widget undo; not experimentally reproduced. Fresh editor session identity or clear undo state; related B05-03.
- **B11-03 — Snapshot overhead and coverage.** `lib.rs:128–145,192,203,268,274,332`, `shape_canvas.rs:771–806`. Scene cloned even when Select press only changes selection or shape rejected; unmeasured cost. Take snapshots only for actual mutations and add desktop-adapter button/edit/overlay tests.

### Performance observations

- **B11-P01:** verified Arc pointer sharing of pen points and image payloads. Distinct deleted/replaced image buffers may remain pinned until history eviction (100 actions). Text strings and table cells/metrics (up to 2500 cells per table) deep-cloned in snapshots; whole scene compared on record. No measured large-table release RSS/CPU. Profile before changing; bounded entry count is not bounded memory bytes.

### Reviewer's reported verification

- Exact 12-step undo/redo round trip across shape kinds, stacking, IDs, next_id, pixels, pen samples and table cells. Combined undo+redo capped at 100. Canceled/no-op/rejected edits and laser don't pollute history or discard redo. Keyboard Ctrl+Z in active editor stays local.
- Scoped fmt and Clippy passed with existing text_render.rs:208 test lint. **71/71 tests** (app 21, engine 26, render 16, scene 8). Two temporary reproductions passed: editor button timing and shortcut isolation, round trip/Arc sharing/table transaction. Reverted tests, clean checks repeated, worktree removed. No live GPU/window/file-dialog tests, large-table release profiling, workspace-wide Clippy or release-baseline validation.
- Reviewer marks B11-01 blocker; B11-02/03 and snapshot profiling optional for this historical branch. Reassess headless transaction risk when callers are added.

## Branch 12 — Save and Open (`feat/12-save-open`)

**Reviewed revision:** `ea206a0`; parent `a16e13a` (branch 11), 40 files +1508/-105; branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Temporary detached tests reverted and worktree removed.

### Carry-forward

46 prior defects OPEN; B02-07 and B06-03 remain PARTIAL. No prior defect fully resolved. B02-07 gains 10 tests but stale comments and text_render.rs:208 lint persist; one smoke test silently skips assertions without env var. B06-03 adds mutual exclusion between file action/image import, dialog parenting/focus concerns remain. B04-02 now reachable on selected pen strokes. B06-04 churn extended to per-frame text/table resize texture creation. B07-02 extended: rectangle draft start/cancel each uploads whole canvas (1+1 reproduced), also triangle/circle by source. B02-P01 significantly improved: tested 100 moves per object kind and 100 area draft steps without canvas uploads; begin/cancel/tap, table cell editing, eraser, undo/redo/open, local-content resize still rebuild/allocate. B01-M03 PARTIAL: Ctrl/Cmd+S, Shift+S, O, N wired; single-key tools still not. Other prior P/M observations unchanged. Disabled Recent/Collaborate/Settings were stage scope.

### New findings

| ID | Reported severity | Finding | Branch 12 | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B12-01 | High | Opening named pipe blocks worker and locks file-busy UI, including close | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B12-02 | Medium | Triangle live/committed stroke mismatch and table draft jumps at release | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B12-03 | Medium | Close request lost during dialogs; file action commits active editor before Cancel; keyboard modal gaps | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B12-04 | Low | Size check after full temp write; image/scene validation and local render rounding edges | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |

- **B12-01 — Blocking file open.** storage/lib.rs:101–106, app/main.rs:428–432,499–504,580–582,667. File::open precedes metadata is_file; Linux FIFO load timed out at 150ms until writer opened. Source-confirmed worker busy UI disables canvas/shortcuts/panels and cancels OS close. Guard nonregular path before potentially blocking open and verify opened descriptor; consider nonblocking Unix open and responsive close. Reviewer high blocker; full live GUI hang not tested.
- **B12-02 — Rendering parity.** interaction_overlay.rs:243–284, shape_canvas.rs:713–727, render/lib.rs:323–344, engine/lib.rs:301–312. Triangle CPU raster apex y=17 versus selected egui mesh y=14.78 (not GPU pixels); table e.g. 10×10 draft jumps to minimum 84×96 on commit, nonopaque grid intersections double blend source-derived. Match live/committed join geometry and table minimum bounds; related B07-01.
- **B12-03 — File interactions.** main.rs:428–432,589–634,666–686. CancelClose sent before busy/notice guard silently drops OS close; New/Open snapshot commits active editor before confirmation so Cancel does not restore editor; no Escape/Enter modal dismissal. Source observations only, native portal UI untested. Coordinate close/confirmation/editor decisions.
- **B12-04 — Validation/resource edges.** storage/lib.rs:70–89; scene/image.rs:15–43,101–120; validation.rs:10–22; render/lib.rs:291–297. Historical JSON save fully writes temp before rejecting >512MiB; hex decoder allocates string+buffer before validating dimensions, rejects uppercase; from_premultiplied accepts invalid pixels/oversized input. Reviewer accepted extreme finite coordinates 1e305 and next_id=u64::MAX; subsequent add safely refuses overflow. Local render width 4097 vs 4096 comment (rounding); extreme density underflow returns None safely. Reviewer's proposal to enforce size cap earlier conflicts with user's later no-arbitrary-cap decision; track actual failure/resource behavior separately, do not introduce cap. Later CBOR path must be rechecked.

### Performance and maintenance observations

- **B12-P01:** 1024×1024 RGBA 4MiB historical JSON hex file 8,388,869 bytes, debug save 258.20ms, load 406.81ms. Source-derived temporary allocations for max image (256MiB hex string +128MiB buffer) not measured peak RAM. Clone on open, rewrite/sync unchanged document on Save. Historical JSON cost superseded on later CBOR line; verify there. No release measurements.
- **B12-M01:** stale comments, Save As only shortcut (approved menu scope), native_open_smoke_test skips without DRAWCRAFT_TEST_OPEN, duplicate open/new handling.

### Reviewer's reported verification

- Verified exact mixed-document save/open, validation failure preserves prior file; temp sibling, flush/sync/rename cleanup by source. Open resets engine history and transient UI state; failed open preserves scene. No claim of power-loss durability.
- Scoped fmt and Clippy passed (existing text_render.rs:208 warning); **81/81 tests** (app 26, engine 27, render 16, scene 8, storage 4; one env-gated smoke test skipped assertions). Two isolated temporary tests pass: FIFO/JSON debug timings/validation and draft uploads/triangle geometry/open reset. Clean checks repeated after temporary tests removed, worktree removed. No live native dialog, GPU, release large-doc profiling or workspace-wide Clippy; current baseline not validated.
- Reviewer marks B12-01 high blocker and recommends B12-02/03 before 1.0; B12-04/P/M optional subject to later verification and product constraints.

## Branch 13 — Text Wrapping (`feat/13-text-wrapping`)

**Reviewed revision:** `6cbead2`; parent `ea206a0` (branch 12); 13 files +709/-85; branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Temporary detached tests reverted and worktree removed.

### Carry-forward

48 previous defects OPEN; B02-07 and B06-03 remain PARTIAL, **B05-02 and B06-04 newly PARTIAL**. None completely resolved. B05-02 fixed right-edge screen wrapping: text_editor.rs:102–112 infinite wrap if no fixed width, fixed width otherwise. Rotated editor remains upright, legacy stretched text unscaled in editor, egui/Parley differ (45pt box, 10 rows/240pt vs 9 lines/216pt). B06-04 wrapped selected text avoids paragraph texture allocation across 60 resize frames; table/nonwrapped text still allocate and color heuristic/image limits remain. B05-01 reproduced no-op edit deselect; B05-03 reproduced shared widget undo leaking between Alpha/Beta; B05-05 fallback mismatch reproduced, now reaches selected rendering (B13-02). B02-07 six added tests, one chunks_exact converted, other lint at text_render.rs:408 and stale comments/env-gated smoke test persist. B01-M03 PARTIAL: clipboard feature enabled native egui events, tool shortcuts unwired. B02-P01 and B05-P01 PARTIAL improved by cached reflow, zero upload in wrapped text resize; old rebuild transitions and egui duplicate measures/layout remain. Other P/M observations unchanged.

### New findings

| ID | Reported severity | Finding | Branch 13 | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B13-01 | Medium | Vertical/jitter resize forces narrow unwrapped text to 16pt and wrapped mode | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B13-02 | Medium | Selected wrapped text diverges from committed rendering in width, clipping and fallback | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B13-03 | Low | Top/bottom text resize cursor advertises no-op operation | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B13-04 | Low | First character shrinks editor selection border vertically by 4pt | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B13-01 — Narrow text resize.** engine/resize.rs:58–62, engine/lib.rs:488–497. Verified "." width 5.76pt, unwrapped, vertical (0,+1) corner drag jumps to 16pt wrapped. Clamp before zero-width-delta check causes accidental reflow. Preserve initial width on vertical/no-op movement; allow exact original width below minimum.
- **B13-02 — New selected text rendering mismatch (related B05-02/05).** interaction_overlay.rs:160–167,252–296, render/text_render.rs:254–324, text_editor.rs:98–142. Reviewer tested 45pt wrap: Parley 41.67×216pt, nine lines; selected egui line width 62.09pt (+17.09pt overflow), editor ten rows/240pt in 224pt rect. Emoji string Parley 3 lines/78pt vs egui 2/48pt; Telugu glyph replacement in egui 7×24 versus Parley 402 ink pixels. Parley line slices re-laid out by egui with differing fonts/advances/trailing spaces; clipping only screen. Match renderer metrics/fallback and proper bounds; do not count original editor-only fallback twice. 
- **B13-03 — Misleading cursor.** engine/lib.rs:386–406,497–513, resize.rs:56, shape_canvas.rs:592–595. Verified top edge hit target returned despite engine rejecting vertical-only resize. Filter unsupported text resize targets in hit and interaction paths.
- **B13-04 — Initial border jump.** text_editor.rs:106,136–142,178–183. Source: empty editor uses 28pt min response height, first content measured 24pt, bottom border jumps 4pt. Consistent bounds.

### Performance and maintenance observations

- **B13-P01** measured debug CPU: 3160-char paragraph 50 widths fresh shaping 802.22ms vs cached 42.85ms (~18.7x in this test). 2250-char paragraph 60 resize/paint frames 101.32ms total (~1.69ms/frame), zero background/paragraph uploads after setup; not GPU FPS. Single TLS cache slot evicts when alternating objects; persistent last string/layout; per-frame reflow line Vec/string/egui galley allocation, rotated text disables vertical culling, editor measures twice and clones string/layout. Source-derived overhead unmeasured separately.
- **B13-M01:** test measures uncached rather than real reflow path; missing existing copy/cut/table paste, rotated/narrow resize, backward compatibility coverage. Duplicate calloop/calloop-wayland-source/smithay-client-toolkit versions from clipboard feature; evaluate dependency cost before changes.
- Headless paste/Ctrl+A+Cut verified CopyText output; real Wayland/X11 clipboard and table cell paste not verified. Legacy branch12 JSON missing wrapped_text loads unwrapped; orphan/non-text IDs rejected. Verified rotated wrapped resize/escape restore, whitespace/tabs/CRLF/extreme inputs per reviewer.

### Reviewer's reported verification

- Whole-workspace fmt exit 1 due empty placeholder files outside scope. Scoped fmt and Clippy exit 0 with one existing text_render.rs:408 lint. **87/87 scoped tests** (app 29, engine 27, render 18, scene 8, storage 5; env-gated smoke test no assertions). Five temporary tests passed across render/storage/app; reproduced B05-01/03 and B13-01/02, compatibility and clipboard events. Clean re-run, worktree removed. No live compositor/GPU, OS clipboard or release profiling; latest baseline not checked.
- Reviewer recommends B13-01/02 before release, B13-03/04 and P/M optional.

## Branch 14 — Canvas Viewport (`feat/14-canvas-viewport`)

**Reviewed revision:** `68d261c`; parent `6cbead2` (branch 13); 11 files +1547/-165; branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Detached temporary tests reverted and worktree removed.

### Carry-forward

52 prior OPEN, four PARTIAL (B02-07, B05-02, B06-03, B06-04), none fully resolved. B02-07 adds ten tests; stale comments, env-gated test and lint remain. B05-02 editor scales font/rect with view but rotated editor, wrap parity, legacy stretch remain. B06-04 density cached during live zoom, table/unwrapped resize churn remains. B09-01 visual eraser remains 10px screen radius, actual point hit; amplified by low zoom. B01-M03 PARTIAL adds Ctrl/Cmd +/−/0, Ctrl-wheel, middle/Space/Hand pan; single-key shortcuts unwired. B02-P01 improves pan and continuous zoom (see B14-P01), mixed text/table settle still rasterizes. Other P/M unchanged.

### New findings

| ID | Reported severity | Finding | Branch 14 | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B14-01 | Medium | Wayland pinch worker constant timer wakeups and possible busy spin on disconnect | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B14-02 | Medium | Editor/draft right after zoom downgrades background to quarter density and delays sharpen | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B14-03 | Medium | Native pinch deltas accumulate while menu/modal blocks input, zoom jumps on dismiss | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B14-04 | Medium | Laser stays screen-fixed during pan/zoom; zoom-scaled handle and eraser hit mismatch | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |
| B14-05 | Low | Space hover cursor overwritten; clamped zoom triggers pointless preview | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B14-06 | Low | Navigation DPI cache key missing; retained overlay textures and inconsistent fallback | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B14-01 — Pinch lifecycle.** linux_pinch.rs:71–90,164–191,224–230. Source confirms 12ms idle and 4ms active poll (~83/250 Hz), ignores read errors/POLLHUP/POLLERR; potential busy spin on disconnected display, pointer capabilities not rebound on removal/re-add. No actual disconnect/CPU measurement. Exit cleanly on fatal errors, manage seat capabilities, review idle polling.
- **B14-02 — Blurry background/settle.** shape_canvas.rs:111–117,215–219,831–835,862–867; canvas_view.rs:117–133,165. Headless zoom1.5 then open editor at +50–70ms yields raster density 0.375 vs expected1.5; early return misses scheduled settle while editor open. Use full-density/reuse for committed raster when vector navigation not active, keep settle timer independent of editor.
- **B14-03 — Queued pinch.** main.rs:502–521, shape_canvas.rs:96–99,135. Headless 5×1.2 pinch samples delivered while blocked then unblocked → 100% to 249%. Drain/discard blocked gestures instead of applying later; real Wayland event delivery not tested.
- **B14-04 — Camera and hit ergonomics.** laser.rs:29–145, shape_canvas.rs:500–520,603,685–792, transform.rs:8–9. Verified fading laser stays (200,200) during pan+(150,80) and zoom2x. Handle radius 8px at 200%, extrapolates 0.4px at 10%, 20px at 500%; hit radius scales similarly, eraser cursor 10px but 0pt world hit (B09-01). World-anchor laser if desired, align screen hit tolerances. Confirm historical handle design and later user requirement for constant-size handles before declaring fixed.
- **B14-05 — Cursor/no-op preview.** shape_canvas.rs:76–83,136,210–214,587–590,768–791; text_editor.rs:168. Reproduced Space held over handle shows ResizeNwSe rather than Grab; source clamped zoom starts unnecessary 250ms preview, corner radius unscaled. Gate cursor ownership and unchanged zoom preview.
- **B14-06 — Navigation caches.** interaction_overlay.rs:274–305,345–360, shape_canvas.rs:831–859. Source: key revision+color no dpi; existing overlay textures retained until edit when navigation can_keep; fixed texture density per gesture blurs at large zoom; selected Telugu fallback mismatch B13-02 can toggle during zoom. Add appropriate key/cleanup and consistent rendering; no GPU memory/dropout measurements.

### Performance and maintenance observations

- **B14-P01** measured headless debug CPU 800×600 mixed scene (8 rectangles, 8 circles, 200-sample pen, 256×256 image, wrapped text, 3×3 table): initial 73.87ms/2 uploads; 40 small pans 1.31ms total/0 uploads; 40 zoom frames 100→300% 25.92ms total/3 initial per-object uploads then zero; mixed-scene settle 166.02ms/one raster upload. Grid tile one upload then zero at tested zooms. Not GPU FPS. Source-derived overscan 4864×3184 at 3840×2160 ~59.1MiB RGBA per pixmap (~118.2MiB two layers; reviewer used approximate decimal-based units), cache clears on every revision/offscreen textures retained during gesture, potential minification shimmering unverified visually.
- **B14-M01:** Linux-specific raw-window-handle/Wayland/rustix deps required by custom pinch path (winit lacks protocol); expand regression coverage for blocked modal pinch, blur/settle, laser, Space cursor, text/table editing zoom, non-Wayland fallback. 
- Reviewer verified camera round trips <1e-3 at tested origins up to ±1e9 and zoom0.1–5, nonfinite inputs ignored, zero-sized regions safe ([0,0] idle/[1,1] live), text placement preserved at zoom2 and dpi1.25.

### Reviewer's reported verification

- Scoped fmt/Clippy exit 0 with existing text_render.rs:408 warning; **97/97 tests** (app 38, engine 27, render 19, scene 8, storage 5; env-gated smoke skips assertions). Two temporary tests passed for geometry and B14-02..05 plus timings; clean re-run, worktree removed. No live Wayland/X11 trackpad, GPU, release-mode benchmark or workspace-wide fmt/Clippy; latest baseline not checked.
- Reviewer recommends B14-01..04 before 1.0, B14-05/06/P/M optional pending latest checks.

## Branch 15 — Object Properties (`feat/15-object-properties`)

**Reviewed revision:** `eb7d5ca`, spanning `87232fb` + `eb7d5ca`; base `68d261c` (branch 14), 17 files +2097/-109, branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Detached tests reverted and worktree removed.

### Carry-forward

58 previous defects OPEN, four PARTIAL (B02-07, B05-02, B06-03, B06-04); none fully resolved. B-01 tiny bounds also inverted for new properties panel, B-02/03 custom property controls lack accessibility metadata/focus. B02-07 ten tests added, stale comments and text_render.rs:461 lint/env-gated smoke persist. B05-02 editor now accepts style size/family/align/spacing, rotated editing/Serif/Parley align defects remain (B15-01/02/04). B06-04 regresses on formatted wrapped text: 1 initial +20 texture uploads over 20 resize frames; unformatted remains zero. B07-01 parity widened to dots and hatching; B11-03 eager snapshots extended by unbuffered color edits. B02-P01 remains PARTIAL; live drag 0 uploads but committed property change invalidates full layers (B15-P01). B01-M03 remains PARTIAL, other P/M unchanged except styles added to scene snapshots and reflow cache keyed by format.

### New findings

| ID | Reported severity | Finding | Branch 15 | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B15-01 | High | Center/right text alignment reverts to left on committed rendering | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B15-02 | High | Formatting rotated text moves visual anchor unexpectedly | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B15-03 | Medium | Custom color picker per-frame history/rebuilds and shortcuts leak while popup open | OPEN | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |
| B15-04 | Medium | Serif editor fallback, rough hatch boundaries and dotted stroke parity | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B15-05 | Medium | Properties panel overlaps bottom controls or inverts on tiny windows; fill-pattern side effect | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B15-06 | Low | Extreme ellipse sketch nonfinite points; tiny rough paths identical to straight | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B15-01 — Alignment.** render/text_render.rs:106–125 vs text_editor.rs:138–143. Parley set_alignment without align after breaking lines; verified short line "a" rendered x21–29 identically left/center/right (including unwrapped right); editor right aligned x231. Apply actual layout alignment with correct available width and parity across paths.
- **B15-02 — Rotated anchor.** engine/lib.rs:196–197 vs scene/lib.rs:233–236. Replacing bounds while retaining unrotated origin moves center and rotated visual origin. Verified 90° text size20→40 shifted top-left (172,52)→(256,-8), 103.228pt. Compensate rotated center as existing table update does.
- **B15-03 — Color/history.** properties.rs:486–500,631–635, main.rs:461–463,520–532. Opacity buffered until release, custom color emits on each changed frame, scene cloned/history and revision bumped; history shortcut processed before popup gate. Popup opening verified; actual SV gradient drag not reproduced, per-frame emission source-confirmed; apply_property synthetic timing B15-P01. Align color transaction boundaries with opacity, route shortcuts appropriately.
- **B15-04 — Renderer parity.** text_editor.rs:113–116, render/lib.rs:301–320,501–505, interaction_overlay.rs:536–584,702–707. Verified Serif only maps proportional sans in editor, CPU serif differs; rough rectangle outline x19–183 versus hatch unrough polygon x20–180 (geometry evidence, actual visual clipping not screenshot-verified); CPU dotted caps versus egui circles spacing differs by source. Match font and stroke geometry; clarify intentional unrough solid fill/table solid-only design rather than treating missing unsupported options as defects.
- **B15-05 — Panel layout.** properties.rs:46–85,346–350. Verified 800×220 panel [116..368,96..176] intersects bottom controls [24..359,136..196]; 16×16 inverted x12..4. Guard feasible bounds and avoid overlap; source: pattern click adds gray fill to unfilled object, confirm intended UX before changing.
- **B15-06 — Sketch math.** scene/style.rs:202–228,245–254, validation.rs:45–48. Reviewer 1e-200 ellipse produced 97 nonfinite points (extreme synthetic case; guard degenerate normal/divisor); 10×10 Cartoonist polygon equals Architect (5 vertices) due >12pt jitter threshold. Preserve intentional design, review tiny-size roughness. Legacy JSON missing styles loads default; orphan IDs/out-of-range width/opacity/text size/spacing rejected; image style accepted with most fields ignored.

### Performance and maintenance observations

- **B15-P01** debug CPU, 1280×800 mixed scene (512×512 image,18 rough/hatch objects,text,3×3 table): 30 direct opacity apply_property frames 7489.51ms (~249.65ms/frame), 90 uploads (3/frame); 30 live drag frames 1.60ms (~0.05ms/frame), zero uploads. Not real color-picker pointer emission count or GPU FPS. Formatted wrapped text resize 20 uploads vs unformatted zero. Profile release baseline before changes; differentiate live opacity UI buffering from committed update benchmark.
- **B15-M01:** accessibility/focus repeated tiles/swatches, property/render alignment and font tests, rotated formatting, legacy styles, color-picker transaction, tiny layout gaps; existing text_render.rs:461 lint and env-gated smoke test.

### Reviewer's reported verification

- Scoped fmt and Clippy exit 0 (one existing lint). **107/107 tests** (app42, engine29, render22, scene9, storage5; env-gated test skips assertions). Five temporary tests passed for alignment, rotated text, serif/sketch/hatch geometry, panel layout/extreme ellipse, legacy validation and timings; right-align probe repeated. Temporary tests reverted, clean re-run, worktree removed. No live GPU/Wayland, real color picker drag, native portal/clipboard or release profiling; current baseline not verified.
- Reviewer recommends B15-01..05 before 1.0, B15-06 and P/M optional pending latest baseline.

## Branch 16 — Selection Handles (`feat/16-selection-handles`)

**Reviewed revision:** `050171c`; parent `eb7d5ca` (branch 15), 7 files +353/-94; branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Detached temporary tests reverted and worktree removed.

### Carry-forward

63 prior OPEN, five PARTIAL: B02-07, B05-02, B06-03, B06-04, **B14-04 newly PARTIAL**. None fully resolved. Fixed handle portion of B14-04: corner 8×8 logical points, rotation/vertex radius4, midpoint radius3, outline gap4, stroke1, rotation offset16, hit radius7/edge5 across zoom 0.1–5 and DPI1/1.25/1.75; physical pixels follow OS scaling. Laser screen-fixed and eraser ring vs center still unresolved, table divider/unselected stroke hit tolerance still world-space. B02-01 2×2 center drag still resizes through 100% zoom, B03-01 10pt midpoint captured by vertices through 100%, B04-01 thin pen still affected, B06-01 480×1.2 image center drag resizes through 100%; low-zoom expansion B16-02. B02-07 adds two tests, lint/stale comments/env-gated smoke remain. B05-02 constant handles now editor too, other rendering defects persist. B02-P01 remains PARTIAL: chrome drawn outside raster, live drag zero uploads; B15-P01 still rebuilds two layers per tested property change. Other P/M unchanged.

### New findings

| ID | Reported severity | Finding | Branch 16 | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B16-01 | High | World-space table divider tolerance steals air and cell clicks at high zoom | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B16-02 | High | Constant-screen hit regions capture normal shape bodies/midpoints and text cursor clicks at low zoom | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B16-03 | Medium | Unselected stroke hits and vertex drag threshold remain world-space | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B16-01 — Table divisor hits.** scene/table.rs:52,426–457; engine/lib.rs:437–450,711–742; shape_canvas.rs:448–468. At 500%, 11 world-point divider radius=55 logical pt, 5pt bounds inflate=25pt; reproduced click 20pt outside captures Left, and 20pt inside active cell exits edit/resizes. At 25% outline gap and divider inflate disagree: 2.5pt out Outer vs 1pt out Divider. Use consistent SelectionMetrics tolerance and prioritize actual edit-area input.
- **B16-02 — Handle overlap and editing (extends B02-01/B03-01/B04-01/B06-01).** scene/transform.rs:81–107,150–183; segment.rs:25–53; engine/lib.rs:452–495; text_editor.rs:76–94. At 10% world padding40/edge50/corner70 captures 20×20 rectangle center (resizes to 5×20), 100pt line midpoint swallowed. Reproduced "Hi" at 25% and "." center at 10% cursor click exits editing to resize. Disambiguate overlap by interior/exterior and nearest target, preserve constant visual size. Earlier small-object bugs remain; log expanded low-zoom/editor impact without treating all repeated cases as new.
- **B16-03 — Stroke body selection.** scene/segment.rs:110–126; pen.rs:73–93; engine/path_edit.rs:22. Unselected line miss at 3 screen pt away at 10/25%, hit at 100%, hits 20pt away at 500%. Pen 5 world pt and vertex threshold2 source-confirmed. Pass zoom-normalized tolerance/drag threshold while retaining sensible headless defaults.

### Performance and maintenance observations

- **B16-P01** measured debug CPU: 41-shape scene 30 moves at 1280×800 1.57ms total/0 uploads, one style update two layer uploads. 200-object mixed scene (100 rect,50 bent arrows,50×200pt strokes) at25% 1000 hover queries 854.26ms total (~0.854ms/query); repeated linear scans, per-call segment Vec, pen without bounds prefilter source-derived. Not GPU FPS.
- **B16-M01:** direct transform tests absent; 1.5 vs 2pt corner rounding, CPU selected-render path retained for headless but no longer desktop. Prior lint/env-gated smoke unchanged.
- Reviewer verifies zoom and DPI geometry with pan/negative bounds/rotation0.7, invalid zoom fallback1, mid-drag zoom finishes. No live physical monitor test.

### Reviewer's reported verification

- Scoped fmt/Clippy exit0 (existing text_render.rs:461 lint), **109/109 tests** (app43, engine30, render22, scene9, storage5; env-gated smoke skips assertions). Three temporary probes passed, updated text/table probe repeated; clean re-run, worktree removed. No live compositor/GPU, physical HiDPI or release profiling; latest baseline not validated.
- Reviewer recommends B16-01/02/03 before 1.0, P/M optional.

## Branch 17 — Fixed Grid (`feat/17-fixed-grid`)

**Reviewed revision:** `e3fdc40`; parent `050171c` (branch 16), 2 files +56/-23, branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Detached temporary tests reverted and worktree removed.

### Carry-forward

66 prior OPEN, five PARTIAL (B02-07, B05-02, B06-03, B06-04, B14-04); none changed status. B02-07 adds one test, earlier lint/comments/env-gated smoke remain. B14-P01 grid minification issue resolved by fixed 250 logical pt mapping (200 texels over 250pt), now upscaling concern B17-02; remaining navigation cache and memory issues unchanged. B02-P01 remains PARTIAL, measured negligible grid cost in warmed live zoom. Other P/M unchanged.

### New findings

| ID | Reported severity | Finding | Branch 17 | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B17-01 | Low | Extreme camera origin overflow/invalid viewport produces nonfinite UVs, empty grid allocation | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B17-02 | Low | Grid tile stretching thickens/softens lines; light grid color ignored | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B17-01 — Grid UVs and viewport.** canvas_view.rs:190–232. Reviewer extreme synthetic origin ±1e308 zoom5 yields NaN UVs; Rect::NOTHING yields -Inf UVs; 0×0 still allocates texture/emits zero-area mesh. Guard positive viewport and finite camera/UV products before drawing; ordinary user reachability not established.
- **B17-02 — Tile visual quality.** canvas_view.rs:186,208–269. Verified 200×200 tile on 250 logical pt: boundary two texels =2.5pt logical width, 7.5pt dash/gap; light pixel gray229 not palette RGB233,234,237. Bilinear upscale 1.25× at DPI1, 2.5× at DPI2, perceptual softness not tested live. Consider matching raster density to grid size/DPI and honor palette, verify intended aesthetic.

### Performance and maintenance observations

- **B17-P01:** verified one 200×200 grid texture (~160KB), no uploads across zoom/pan/resize/DPI changes or hide/show, theme change one upload+one free. Warmed mixed scene 40 live zoom frames grid off2.11ms vs on2.14ms debug CPU, zero uploads both, not GPU FPS.
- **B17-M01:** original single test UV arithmetic only; cache/invalid viewport/extreme origin and anchored zoom regression coverage absent. Preexisting text_render.rs:461 lint/env-gated smoke remain.
- Approved grid behavior verified: major250pt, minor50pt fixed at eight zooms 0.1–5 and fractional DPI; objects scale normally, pan phase screen1:1, cursor zoom then reverse UV error<1e-3, phase moves with projected world origin (intentional visual reference, not snap grid). No scene/engine/hit/edit changes; correct layer order, tile seam addressed by symmetric boundary texels.

### Reviewer's reported verification

- Scoped fmt/Clippy exit0 (existing lint); **110/110 tests** (app44, engine30, render22, scene9, storage5; env-gated smoke skips assertions). Two temporary tests passed including UV, tile, cache and timings; reverted, clean re-run, worktree removed. No live GPU/Wayland screenshot/manual resize or release FPS; latest baseline not verified.
- No new release blocker; B17-01/02 and P/M optional.

## Branch 18 — Color Picker (`feat/18-color-picker`)

**Reviewed revision:** `c1f0691`; parent `e3fdc40` (branch 17), 5 files +694/-27, branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Detached temporary tests reverted and worktree removed.

### Carry-forward

67 previous OPEN; six PARTIAL (B02-07, B05-02, B06-03, B06-04, B14-04, **B15-03 newly PARTIAL**). None fully resolved. B15-03 SV/hue/alpha now buffer until release: 0 drag commits, 1 on release, one undo; history shortcuts gated while custom picker open. HEX still commits each valid edit and ordinary egui ComboBox popup shortcut gating missing. B-02/03 accessibility gap extends to custom picker. B02-04/05 canvas blocked while picker open but previous gaps unchanged. B02-07 three tests added, prior lint/comments/env-gated smoke remain. B14-03 pinch queue persists during picker. B15-P01 and B02-P01 remain PARTIAL/unchanged bottleneck: committed styles and selection switch full layer rebuild (B18-P01); other P/M unchanged.

### New findings

| ID | Reported severity | Finding | Branch 18 | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B18-01 | High | White on unfilled shape silently does nothing; no live drag preview | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B18-02 | Medium | Valid HEX edits commit before Enter/Escape; preset and pattern conflict with picker state | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B18-03 | Medium | Picker overlaps properties or clips on narrow/short viewport; stale scroll anchor | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B18-04 | Low | Angular gradients/opacity corners and repeated checkerboard shapes | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B18-05 | Low | File shortcuts active while picker open; outside click leaves selection | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B18-01 — None vs white and drag preview.** properties.rs:650–660; color_picker.rs:21–30,149–162,227–235. None fill initializes applied white; equality guard skips white commit. Verified click white leaves fill None. 10 SV steps no scene/swatch preview, release sets Some([26,51,127,255]), one undo returns None. Distinguish absence from actual white; preview without creating per-frame history entries.
- **B18-02 — HEX and cross-controls.** color_picker.rs:117–125,225; properties.rs:346–350,623. Verified valid #00FF00 commits before focus loss; backspace invalid then Escape closes leaving green. Source: preset any channel closes picker, setting fill pattern injects gray without updating picker. Choose explicit commit/rollback semantics, synchronize target state and scope closure. Related B15-03.
- **B18-03 — Placement.** color_picker.rs:12,46,246–263; properties.rs:656. Verified 480×500 picker [210..472,132..473] overlaps props [12..264,96..496]; 800×320 picker bottom349 clips opacity. Anchor captured once, stale on scroll by source. Clamp/scroll to available viewport and refresh anchor; preserve contextual design.
- **B18-04 — Gradient shapes.** color_picker.rs:165–171,325–379. Sparse rounded rows produce bevel/pointed Hue/SV corners; opacity square. Headless output 64 foreground primitives incl checkerboard; exact appearance on monitor unverified. Improve rounded sampling/clipping within existing design.
- **B18-05 — Modal lifecycle.** main.rs:442–460,617–670; color_picker.rs:51,219–224. File shortcuts not gated by picker, foreground picker over default middle-order file window source concern; actual headless disabled UI did NOT commit despite popup; live z-order/click-through unverified. Outside-click closes picker but selection remains (ISSUES.md report); confirm UX intent. Close picker for file actions as appropriate.

### Performance and maintenance observations

- **B18-P01** measured debug CPU 1280×800 mixed 19-object scene (512² image/18 rough-hatched shapes): initial187.15ms/2 uploads, first selection261.95ms/2, deselect184.92ms/1, reselect246.07ms/2, switch253.17ms/2. Ten SV drag steps 0 commits/canvas uploads (9 egui font/tooltip uploads), release254.81ms/3 total uploads (two layers plus UI delta). ISSUES.md same-object fast report was much smaller drawing; cache cleared on deselect, expensive full raster rebuilds in dense test. Not release GPU FPS. Later simple-vector perf/30 results separate.
- **B18-M01:** missing original regression tests white None, HEX Escape, bounds, history/modal; old lint and env-gated smoke. Only branch 18's initial ISSUES.md in scope, later reports not historical evidence.
- Verified all 16,777,216 RGB colors roundtrip exactly through HSV; alpha0 independent RGB preserved; HEX # optional, case-insensitive exactly six hex digits, invalid strings rejected.

### Reviewer's reported verification

- Scoped fmt/Clippy exit0 (existing text_render.rs:461 lint), **113/113 tests** (app47, engine30, render22, scene9, storage5; env-gated smoke skips assertions). Temporary picker/math/layout and corrected end-to-end probes passed; first test harness selection ordering failed then corrected. Reverted tests, clean rerun, removed worktree. No live compositor/gradient screenshot, Tab or OS clipboard HEX, live modal, release profiling; release baseline not checked.
- Reviewer recommends B18-01..03 and B15-03 remaining before 1.0, B18-04/05/P/M optional except measured performance bottleneck already logged.

## Branch 19 — Multi-selection (`feat/19-multi-selection`)

**Reviewed revision:** `efb6318`; parent `c1f0691` (branch 18), 8 files +504/-44; branch 01 merge base `aeaaeee`. Source: user-pasted AI review, 2026-12-31. Isolated temporary tests reverted and worktree removed.

### Carry-forward

72 prior OPEN, six PARTIAL (B02-07, B05-02, B06-03, B06-04, B14-04, B15-03); none fully resolved or changed status. B02-07 two tests added, old lint/comments/env-gated smoke remain. B11-03 eager scene clone now also every empty-space/marquee press. B14-04 constant screen selection padding extends multi-box, laser/eraser remain. B02-P01 regresses: marquee drag cheap but multi-move full raster each sample; selection/release/clear rebuilds (new B19-01/02). Other P/M unchanged.

### New findings

| ID | Reported severity | Finding | Branch 19 | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B19-01 | High | Collective movement full viewport raster/upload every pointer sample | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | NOT VERIFIED |
| B19-02 | Medium | Marquee completion/empty marquee/deselection rebuild unchanged raster | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | NOT VERIFIED |
| B19-03 | Low | Multi-selection persists across other tools and Escape ignored there | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B19-04 | Low | Thin-axis marquee rejects narrow sweeps enclosing zero-thickness lines | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B19-01 — Multi-move raster cost.** engine/lib.rs:593–601,625–632; shape_canvas.rs:949–1044. Single move transform_changed/live_motion_revision, multiple increments raster revision; selected() None bypasses single overlay, full scene render+upload. 20 mixed objects at1280×800, 30 frames 4694.96ms total (~156.50ms/frame, max166.09), 30 full-canvas uploads; single move 2.51ms total (~0.08/frame), 0 uploads. Debug headless CPU, not GPU FPS. Reuse stationary content and live selected objects, preserve layering and history.
- **B19-02 — Redundant revision.** multi_selection.rs:56–72, engine/lib.rs:451–453,641–643, shape_canvas.rs:909–930,1015. Raster selection chrome absent; complete_marquee always bumps revision even empty, clear bumps on multi change. Verified empty marquee, multi select, clear each revision+1; release161.25ms/1 upload, deselect156.08ms/1 upload. Separate multi-selection chrome state from raster invalidation, preserve single-overlay transitions. Related B02-P01.
- **B19-03 — Tool lifecycle.** main.rs:607–608,832,848,857; shape_canvas.rs:762–770. Verified non-Select Escape ignored, box still painted. Eraser clears on begin; Hand/Laser don't. Confirm intended UX (hide or clear selection, idle Escape) rather than assume.
- **B19-04 — Thin marquee.** multi_selection.rs:57–60,81–132. Source: width OR height <3/zoom rejects thin sweeps including zero-height line/pen. Geometry containment ignores stroke width/rough wobble intentionally. Existing threshold may be approved; change only if 1D sweep required.

### Performance and maintenance observations

- **B19-P01:** multi_selection_box twice/frame, O(N*M) linear membership and temporary point Vec allocations. N200 M100,1000 calls101.46ms debug (~0.10/call), secondary to B19-01. Eager scene snapshot B11-03. ISSUES.md multi-selection lag isolated: marquee motion 30 frames1.38ms/0 uploads, actual move156.5ms/frame, release/clear ~160ms. 
- **B19-M01:** shipped reverse-marquee and shared-move tests, gaps for uploads, cancellation, zoom/containment/erase/open lifecycle, revision invariant. Temporary tests verify member erase clears all multi-selection (no singleton stale), singleton promoted to selected, reverse/rotated/arrow wings/0-height geometry, NaN guard, cancel preserves scene/redo, atomic one-step mixed move undo/redo, zoom2 pan(-50,-25) dpi1.75 screen delta(+20,-10)→world(+10,-5), UI occupied click blocked, text/table double-click blocked while multi-selected. Headless default texture limit required smaller DPI test view; not proven native GPU failure.

### Reviewer's reported verification

- Scoped fmt/Clippy exit0 (existing text_render.rs:461 warning); **115/115 tests** (app48, engine31, render22, scene9, storage5; env-gated smoke skips assertions). Two temporary probes final exit0 after harness adjustments; clean rerun, worktree removed. No live compositor/physical HiDPI/GPU FPS/release benchmark, latest baseline not checked.
- Reviewer recommends B19-01/02 before release, B19-03/04/P/M optional.

## Branch 20 — Grouping (`feat/20-grouping`)

**Reviewed revision:** `d3ac8989f4266d36863b23d8ccec81c3343f4d99`, exact parent `efb6318af3f55ad7ed68d142eeb076b066ef0396` (branch 19). Branch 01 merge base `aeaaeee`; final two branch01 commits not inherited. 21 files +496/-27. Reviewed by dot on 2026-12-31 (not an external report). Read AGENTS.md, ARCHITECTURE.md (active and historical), FEATURES.md, ISSUES.md and all 82 ledger rows; inspected full branch diff, grouping specs/comments and selected code-review skill guidance. Historical ISSUES.md explicitly defers selecting an individual group member; not a missing release feature. Detached worktree at exact revision, separate reflinked build cache; no production edits. Reverted probes and removed worktree; active HEAD `6091dcd` and pre-existing status preserved.

### Carry-forward (82 IDs; see all updated tables above)

76 prior OPEN, six PARTIAL (B02-07, B05-02, B06-03, B06-04, B14-04, B15-03). None fully fixed. For unchanged findings, status is source/diff carry-forward from prior historical review, not independent reproduction of every old bug. Evidence by range:

| Prior ID/range | Status | Branch 20 evidence/evolution |
|---|---|---|
| B-01..09 | OPEN | Unchanged toolbar layout, focus, fonts/theme and picker code; B-02/03 extend to grouping.rs:20–24 custom button lacking WidgetInfo/focus style; B-01/B-06 placement concern extends to group control (tested, see B15-05 below). |
| B02-01..06 | OPEN | Engine/lib.rs:444–529 single-object handle paths retained; shape/drawing threshold, Escape, pointer route and raster geometry not fixed; grouping control adds occupied rect for normal clicks. |
| B02-07 | PARTIAL | Four new tests (115→119); existing lint, stale comments, env-gated smoke unchanged. |
| B03-01..05, B04-01..04 | OPEN | No segment, pen, renderer or hit-test geometry changes; group selection reuses world_bounds. |
| B05-01,03..05 | OPEN | Text widget/edit/render unchanged, app only prevents individual edit while grouped (deferred by user). |
| B05-02 | PARTIAL | Historical wrapping/handles progress retained; font/layout/rotation parity unchanged. |
| B06-01..02 | OPEN | Import/storage image placement, image hit and SVG implementation unchanged. |
| B06-03..04 | PARTIAL | Import exclusion and wrapped-text optimization retained; native dialog and formatted-text texture churn unresolved. |
| B07-01..03, B08-01..04 | OPEN | Rendering, draft transitions, path integration and table editing unchanged; grouped table dividers intentionally disabled in engine/lib.rs:787–803. Ungrouped table defects persist. |
| B09-01..02, B10-01..02 | OPEN | Eraser/laser code unchanged; scene deletion prunes group membership but does not fix sweep/cursor issues. |
| B11-01..03 | OPEN | History/editor timing, cell transaction boundaries and eager clone unchanged; toggle_group adds scene snapshot for real edit, not a fix. |
| B12-01..04 | OPEN | Storage production save/load untouched; FIFO open order, modal, size cap and validation gaps persist. New groups validate separately. |
| B13-01..04 | OPEN | Resize/text render/editor untouched. |
| B14-01..03,05..06 | OPEN | Pinch, camera, background settle, Space cursor and DPI/cache code unchanged. |
| B14-04 | PARTIAL | Constant handles retained; remaining laser/eraser/stroke issues unchanged. |
| B15-01..02,04..06 | OPEN | Text alignment/rotation, parity and sketch math unchanged. B15-05 **reproduced extended to group button** via properties.rs:59–104 and grouping.rs:6–8: 16×16 rect [12,104]–[4,164] inverted; at 800×220 [116,104]–[240,164] intersects bottom bar [24,136]–[359,196]. Same root cause, no duplicate defect ID. |
| B15-03 | PARTIAL | Buffered picker gestures and shortcut gate retained, HEX/other popup issue unchanged. |
| B16-01..03 | OPEN | Single-object metrics/hits unchanged for ungrouped objects; grouped members intercepted as a set, not a fix. |
| B17-01..02 | OPEN | Fixed-grid implementation untouched. |
| B18-01..05 | OPEN | Picker unchanged except shared floating bounds extraction preserving old behavior; defects remain. |
| B19-01..04 | OPEN | Multi-move and selection raster rebuild reproduced for persistent groups below. Tool-switch Escape/chrome underlying logic unchanged; thin marquee threshold unchanged. |

Prior P/M: B01-M03 remains PARTIAL (no group shortcut implemented/approved at milestone); B02-P01 remains PARTIAL, group movement and metadata changes rasterize; B19-P01 membership scans persist and expand to group filtering (B20-P01/P02). All other prior P/M remain as documented; no rewrite of historical measured numbers.

### New findings

| ID | Reported severity | Finding | Branch 20 | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B20-01 | Medium | Valid native files with reordered group members show Group instead of Ungroup after marquee; action does nothing | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B20-02 | Medium | Group/Ungroup metadata-only edit forces full-canvas repaint of identical geometry | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | PARTIAL | NOT VERIFIED |

- **B20-01 — Validated membership order inconsistency (reproduced).** scene/grouping.rs:6–11,44–49,68–73; engine/multi_selection.rs:25–49,103–120. Normal group_shapes stores members in stacking order, and marquee produces scene-order IDs. groups_valid checks uniqueness/existence/cardinality but not order; selection_is_group compares vectors in order. Created valid native JSON by saving group [a,b] then swapping membership to [b,a]. load succeeds; marquee selects [a,b], selection_is_group=false, toggle_group returns false (group_shapes detects identical set). Clicking member instead selects [b,a] and Ungroup succeeds. Expected: same complete group is recognized regardless of valid membership order. Impact: externally edited/reordered valid native file presents wrong action with silent no-op. No normal in-app creation path produced reversed order in tests. Compare set membership/order-independent or canonicalize loaded group order; preserve stacking, add round-trip regression. Medium, rare but concrete.
- **B20-02 — Metadata-only redraw (reproduced/benchmarked; related B19-02).** engine/multi_selection.rs:33–48 increments raster revision on group/ungroup although scene shapes, style and stacking unchanged; shape_canvas.rs:967–1044 uses full raster when selected() None. New group toggle action changes membership/history, not pixels or selection chrome geometry; revision needed for document observers but not a raster rebuild. Separate render invalidation from document revision. Measured grouping engine 0.0447ms then paint+tessellate 98.19ms/one 1920×1200 texture; ungroup engine 0.0113ms then 97.05ms/one upload. Expected metadata action avoids raster upload; impact perceptible pause on contextual button. B19-01/02 still open, do not duplicate movement/selection performance under new IDs.

### Performance and maintenance observations

- **B20-P01 — Measured** debug headless 1280×800, 19-object scene (13 rotated styled rectangles/circles/triangles, line, arrow, pen, native text, image 64², table with cell), paint + egui tessellation. Initial 131.92ms/2 uploads (font + raster); marquee release 107.88ms/1; group 98.19ms/1; clear 96.44ms/1; select group by member 96.83ms/1; 12 group move frames total1171.57ms, mean97.63ms max101.79ms, 12 full raster uploads [[1920,1200]]; release0.17ms/0; ungroup97.05ms/1. CPU timing, not release/GPU FPS. Different fixture than earlier B19 timings, not speedup claim. B19-01/02 reused by group; ISSUES.md responsiveness confirmed.
- **B20-P02 — Source-derived** group_of searches each group and its Vec membership; complete_marquee clones selection then for each member calls group_of + group.iter().all(|m| enclosed.contains(m)). Large fully enclosed single group can do O(M²) membership checks per outer member, hence O(M³) worst case; not benchmarked. Shared multi_selection_box scans O(N*M) repeatedly in hover/paint/group placement. Profile large groups first; use set or evaluate each group once, not new architecture without measured need.
- **B20-M01 — Coverage/a11y:** new grouping.rs custom ui.interact lacks WidgetInfo focus treatment (extends B-02/03); approved Group/Ungroup 124×60 shared button verified by shipped test, not visual monitor. Group control placement inherits B15-05. Missing tests for reversed native membership, large group scans, mixed group payload/undo and performance; prior lint remains. Flat groups by explicit design; no independent group ID allocation or nesting, no new requirement for keyboard shortcut/double-click member edit.

### Verified behavior / commands and results

- Clean baseline and post-probe rerun (all exit 0), from isolated branch20:
  - `cargo fmt --check -p drawcraft_scene -p drawcraft_engine -p drawcraft_render -p drawcraft_storage -p drawcraft_app`
  - `cargo clippy --offline -p drawcraft_scene -p drawcraft_engine -p drawcraft_render -p drawcraft_storage -p drawcraft_app --all-targets --message-format=short -j2` (one existing lint text_render.rs:461:18 chunks_exact).
  - `cargo test --offline -p drawcraft_scene -p drawcraft_engine -p drawcraft_render -p drawcraft_storage -p drawcraft_app -j2`: **119/119** (app49, engine32, render22, scene10, storage6; native_open_smoke_test skips assertions unless env set). Four added tests vs 115 in branch19.
- Temporary `cargo test --offline -p drawcraft_app -j2 review_b20 -- --nocapture --test-threads=1`: final exit0, **3/3**. Initial probe errors were harness API misuse and dropped texture delta, corrected in temporary harness, not product defects.
- Verified: singleton/duplicate/orphan/partial group rejection; merge of complete group plus outsider retains stacking; invalid singleton/duplicate/orphan/overlap memberships rejected by load; branch19-shaped file without groups roundtrips; canonical group round-trip covered by existing test. Whole group moves exactly with every mixed fixture payload/rotation intact (grouped scene equals expected after translation); canceled drag leaves scene untouched; three total atomic undo entries group/move/ungroup, exact redo, no-op click preserves redo; direct erase member prunes membership and undo restores exact group; new empty scene clears history/selection. Existing test verifies partial marquee excludes entire group, clicking any member selects whole group, outsider unchanged; existing app test verifies contextual button press/release does not start marquee. Source guards individual text/table edit and divider when grouped. No separate mixed grouped save round-trip added (mixed payload storage baseline + simple group native round-trip), no live GPU/Wayland/HiDPI visual, manual picker/modal or OS clipboard/file-dialog runtime; no release benchmarking; no workspace checks outside five implemented crates.
- Temporary edits reverted, clean worktree removed, only original two worktrees remain. Active HEAD `6091dcd566ecfa3c15ffec0bdc06442a59569f54`; existing modified ISSUES.md, interaction_overlay.rs, shape_canvas.rs and untracked ledger unchanged by review itself. No commit/push/merge.

### Release blockers vs optional

- Existing carried high/critical and interaction risks remain subject to release-baseline verification. B19-01/02 and B20-02 should be addressed together in performance pass; B20-01 should be fixed for robust accepted native documents. Extend B15-05, B-02/03 to grouping control rather than duplicate.
- B20-P02/M01 profiling and coverage optional after functional/performance blockers; independent group-member selection explicitly deferred. No claim of current release readiness or current baseline defects from historical review alone.

## Branch 21 — LaTeX (`feat/21-latex`)

**Reviewed revision:** `86112de9a421896beb1ebb55df6f0b25463934f1`, exact parent `d3ac8989f4266d36863b23d8ccec81c3343f4d99`; branch01 merge base `aeaaeee`. 12 files +481/-71. Reviewed by dot on 2026-12-31 using isolated detached worktree and separate build cache. Read branch docs, all prior ledger IDs and code-review guidance; full diff covers math, render, editor, resize, dependencies. No production changes. 

### Carry-forward (84 IDs; all original tables updated)

78 previous OPEN, six PARTIAL: B02-07/B05-02/B06-03/B06-04/B14-04/B15-03. None fully resolved. Source/diff carry-forward for unchanged code (not re-reproduction of each earlier bug).

| Prior IDs | Status | Evidence/evolution |
|---|---|---|
| B-01..09, B02-01..06 | OPEN | Main layout, picker, hit and theme paths unchanged; editor action adds literal-dollar transform gating only. |
| B02-07 | PARTIAL | Four tests added (119→123); old chunks_exact warning at text_render.rs:550, stale comments, env-gated smoke remain. |
| B03-01..05, B04-01..04 | OPEN | Segment/pen/engine handle paths unchanged. |
| B05-01,03..05 | OPEN | No-op edit deselect and fixed widget ID remain; blank close timing in main unchanged, outline-only fallback persists. |
| B05-02 | PARTIAL | Raw source editor correctly measures LaTeX literal input and then commits rendered math bounds (intentional). Rotated editor upright and nonmath wrapping/fallback issues remain. |
| B06-01..02 | OPEN | Import/image/SVG code unchanged. |
| B06-03..04 | PARTIAL | Import exclusion preserved. B06-04 extends to wrapped math AND ordinary literal-dollar text: interaction_overlay.rs:179–185 excludes any dollar from GPU text path. Tested math resize uploads ten local-content textures over ten steps; plain wrapped fast path unchanged. |
| B07-01..03, B08-01..04, B09-01..02, B10-01..02 | OPEN | Renderer path changes only standalone text; table uses existing fit/layout without equation parsing; segment/pen/table/eraser/laser untouched. |
| B11-01..03, B12-01..04 | OPEN | Editor history timing and cell transaction unchanged; storage loader, legacy limit, close/modal paths unchanged. |
| B13-01..04 | OPEN | resize.rs:58–62 clamp before zero delta persists; B13-02 selected wrapped plain text still re-layout, math now uses actual bitmap; top/bottom hit/initial border issue unchanged in ordinary editor. |
| B14-01..03,05..06 | OPEN | Pinch/camera/settle/overlay DPI key unchanged. |
| B14-04 | PARTIAL | Constant handles retained; laser and eraser remaining defects unchanged. |
| B15-01..02,04..06 | OPEN | text_render.rs:162–170 still calls set_alignment not align; engine/lib.rs:198–202 still pins unrotated origin while formatting changes dimensions. Serif/rough/stroke/props issues unchanged. |
| B15-03 | PARTIAL | Custom picker buffering retained, HEX/other popup behavior unchanged. |
| B16-01..03, B17-01..02, B18-01..05 | OPEN | Table/segment/pen hits, grid and picker not modified. |
| B19-01..04, B20-01..02 | OPEN | Group membership/order and multi raster revision paths unchanged. |

P/M: B01-M02 unused ratex-render dependency removed (Cargo.toml/lock); other earlier scaffolding/dependency issues unchanged. B02-P01/B05-P01 PARTIAL: wrapped containing dollar now local raster, literal math editor shapes source fresh every frame via measure_source_text; cached committed math layout single TLS slot, SVG tree not cached (B21-P01). All earlier P/M otherwise kept as documented; no new assertion of current release status.

### Findings

| ID | Reported severity | Finding | Branch 21 | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B21-01 | Medium | Literal dollar sign in legacy unwrapped text changes rendering fit even with no parsed formula | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B21-02 | Medium | Explicit TeX black replaced with containing text color | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B21-03 | Medium | Corner resize increases equation/text box but does not scale contents (existing reported UX gap) | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B21-04 | Low | Adjacent inline math without separator stays literal | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B21-01 — Legacy geometry regression.** render/text_render.rs:301–329 uses math/unfitted path if text.contains('$') even when math paragraph has zero equations. Parent default unwrapped text uses fit-to-bounds path. Reproduced legacy 300×90 bounds [20,20]–[320,110]: "Price $5" ink extent x21–97/y22–41; "Price 50" (fit path) x26–315/y35–92; escaped dollar likewise x21–104/y22–41. Parent source confirms literal-dollar text previously followed same fit path as any ordinary default unwrapped text; no separate parent pixel replay. Stored geometry/source unchanged but old drawings with fitted text no longer fill their boxes. Route by actual math content rather than mere '$' when preserving legacy nonmath behavior, consider same guard for overlay. Existing intentionally literal fallback tests preserve contents.
- **B21-02 — Explicit black lost.** math/lib.rs:52–69 compares Color::BLACK to infer default ink, loses distinction explicit black vs unspecified default. Tested SVG for x and textcolor{black}{x} both emitted rgba(0,255,0,0.5) with green base; explicit red emitted rgba(255,0,0,0.5). Pixel test: black-command rendered 61 green pixels, zero gray, same as plain x. Expected explicit TeX colors preserved per doc comment. Preserve provenance of default color or choose explicit documented policy; opacity still respected.
- **B21-03 — Corner sizing (user-reported in historical ISSUES.md:36 and deferred, not demonstrated newly introduced in branch21).** engine/resize.rs:51–73 and lib.rs:847–874: corner targets use horizontal-only fixed-font reflow, vertical delta ignored. Verified standalone fraction/root original bounds 64.34×25.90pt, +50x/+30y corner movement ->114.34×25.90pt, original font20 unchanged, wraps true. Source retained, exact undo/redo works. User requests corner proportional text/equation scale while side handles wrap; record existing approved/deferred UX gap separately, don't fix without authorization.
- **B21-04 — Adjacent inline delimiter ambiguity.** math/lib.rs:123–143: when searching for inline closing $, double $$ skipped (even if closes previous and opens next). Verified '$x$$y$' 0 equations, raw text retained; '$x$ $y$' correctly produces two. If adjacent inline equations expected, improve unambiguous delimiter handling or document whitespace separator. No lost source, low priority; deliberate display delimiter grammar may be intended.

### Performance and maintenance

- **B21-P01 (measured debug CPU):** sample '$\\frac{1}{2}+\\sqrt{x}$' selected 10 corner resize frames (800×600) 16.13ms total incl paint/tessellation, 10 local texture uploads. B06-04 regression extends to math; don't infer actual displayed FPS. 40 varying widths same paragraph27.37ms (first/cache warmup included), 40 distinct math strings14.40ms (different warm state and widths, not comparable speed claim); 10 boxes, five warmed full scene rasters 1000×650 math246.42ms vs plain275.00ms (different strings/glyphs, **no claim math slower/faster universally**). Source: text_render.rs:115–149 single cached paragraph, every equation render clones display list, emits SVG and reparses usvg tree (423–434); source editing with '$' bypasses cached measure at 223–231. Profile real mixed-render workloads; no extra cache without evidence.
- **B21-M01:** parser includes upstream RaTeX recursion checks; layout validation invoked after layout, not proof of bounded arbitrary resource use. Tested bounded malformed/deep inputs only, no extreme denial-of-service stress or "never panics" guarantee. Removed unused ratex-render dependency, shared render→math crate no reverse/desktop dep. Missing regressions for adjacency, explicit black, legacy dollar fitting, corner sizing/per-frame upload. Public text_reflow_lines ranges refer to layout placeholder text for parsed math; current desktop gates dollars, future callers must not slice raw source with these indices. No issue for current guarded path.

### Verified behavior / commands and results

- Clean baseline and post-revert scoped checks all exit0: `cargo fmt --check`, `cargo clippy --offline --all-targets --message-format=short -j2`, `cargo test --offline -j2` each scoped to `-p drawcraft_scene -p drawcraft_engine -p drawcraft_render -p drawcraft_storage -p drawcraft_math -p drawcraft_app`. **123/123 passed** (app51, engine32, math1, render23, scene10, storage6; native_open_smoke_test conditional), existing one lint at text_render.rs:550.
- `cargo test --offline -p drawcraft_math -p drawcraft_render -p drawcraft_app -j2 review_b21 -- --nocapture --test-threads=1` final exit0 **4/4 temporary probes**. Verified inline/display mixed prose; fractions, roots, integrals, matrices, aligned derivation, multiline display, escaped/unmatched/invalid/empty source kept, 40 nested braces rejected safely; 361-char repeated expression parsed in2.67ms. Inline math x width11.43 equals layout width; tested opacity0 yields zero pixels,50 max128,100 max255; red stays red. Nested display box height53.20 and subsequent prose line accommodated at spacing0.8/normal/2. Existing test confirms exact inline baselines and wide atomic formula protection, rendered ink, raw editor source extent+commit, resize/re-edit/undo JSON round trip. Temporary corner resize test preserves source and exact undo/redo. Grouping and old nonmath storage tests retained; not independently UI-tested group with equation or actual live zoom/rotation parity. No native compositor/GPU, OS inputs or release profiling. No guarantee of arbitrarily long/adversarial math robustness.
- Reverted all three test files, clean rerun, removed detached worktree. Active HEAD `6091dcd`, status exactly preserved (existing ISSUES.md and two performance source mods + untracked ledger). No source edits/merge/push.

### Release triage

B21-01 backward compatibility and B21-02 explicit color correctness worth fixing before stable release if reproduced on release code. B21-03 logged/verified user-requested sizing behavior, previously deferred; confirm prioritization. B21-04 ambiguity optional; B06-04/B21-P01 responsiveness and existing blockers recheck on actual baseline. 


## Branch 22 — LaTeX Autocomplete and Checkboxes (`feat/22-latex-autocomplete`)

**Reviewed:** `8c91249` including `033d0bf`, base `86112de`, merge base with branch01 `aeaaeee`. 14 files +1444/-25. Dot review 2026-12-31. Isolated detached worktree, no production edits. Later branches 23–29 descend from `033d0bf`, NOT the checkbox/checklist commit; relevant findings are not inherited there until cherry-pick onto branch30.

### Carry-forward (88 IDs)

82 OPEN, six PARTIAL unchanged. All prior table rows rechecked by diff/source, not each independently reproduced. B02-07 now removes previous chunks_exact lint (strict scoped lint clean); stale comments/env-gated smoke and coverage gaps remain. B05-03 fixed widget ID still present text_editor.rs:177, B05-04 commit paint timing unchanged. B21-01 legacy dollar rendering, B21-02 explicit black, B21-03 corner scaling and B21-04 adjacent-inline parser unchanged. B-02/03 accessibility gap extends to custom autocomplete rows; B02-04 popup consumes input via separate bounds. B01-M03 PARTIAL keyboard completion implemented, not tool shortcuts. B06-04 and all other partials retain prior limitations. Other P/M unchanged except new preview caches described below; full branch21 math code remains unchanged apart from exact checkbox recognition and preview function.

### New findings

| ID | Reported severity | Finding | Branch 22 | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B22-01 | Medium | Checkbox command works only when entire formula is exactly cb{0}/cb{1} | OPEN | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | OPEN | NOT VERIFIED |
| B22-02 | Medium | Autocomplete duplicates existing arguments if caret at command boundary before braces | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B22-03 | Low | Checkbox suggestions lead bare backslash menu rather than following desired ordering | OPEN | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | OPEN | NOT VERIFIED |
| B22-04 | Low | Very short popup displays header but cannot fit result rows | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B22-01** math/lib.rs:25–32,112–120 exact match dispatch. Tested standalone checked/unckecked and mixed prose with separate formulas (three parsed), but `$\\cb{1}\\Rightarrow$` and `$\\cb{0}+x$` produce zero equations and render raw. User specifically wanted checkbox to behave like other commands in one math region; retain editable source and compose with normal math, not a click handler. Invalid cb{2} raw is correct.
- **B22-02** completion.rs:602–659, app/latex_autocomplete.rs:180–190. Reproduced actual headless editor pasted `$\\frac{a}{b}$`, moved left seven times to before arguments, popup opens; Tab -> `$\\frac{a}{b}{a}{b}$`. Suffix guard only following ASCII letter; existing argument braces remain. Avoid full-template completion in front of existing arguments or replace only command name; preserve source.
- **B22-03** completion.rs:12–24,625–641. Bare backslash returns 117 entries, first cb,cb,int,int. c query 36 results (8 prefix, 28 descriptive), first cb,cb,cos,cdot,cup,cap,cdots,chi. Descriptive search intentional as branch22 original tests require it; bare checkbox-first priority conflicts with user feedback, not parser failure. Clarify ranking/first-letter behavior; no click feature.
- **B22-04** latex_autocomplete.rs:148–173,230–242. Height clamped to at least1 while header37+padding6 fixed, scroll row rect may be non-positive; 100×50 viewport popup remains open in headless probe, no assertion of real screenshot or crash. Source-derived clipped/unusable results; hide or compact on insufficient room.

### P/M

- B22-P01 source: caches up to 117 templates × theme, 104×64 RGBA ≈26KiB per texture (about 3MiB per full theme, not measured GPU memory); visible rows render lazily, full results built/cloned/sorted per edit frame, scroll loops all rows. Profile actual typing before optimizing. No release FPS measured.
- B22-M01 checkbox comment says interactive though user explicitly source-only; doc checklist part of checkbox commit and later cherry-pick, not baseline readiness proof. Missing argument-boundary/compound checkbox/tiny-screen regression tests. Bench baseline branch22 scoped tests includes parser-valid templates and preview/pointer/keyboard flow.

### Verification

Scoped fmt, Clippy --offline --all-targets -j2, tests --offline -j2 on scene/engine/render/storage/math/app all exit0 before and after removing probes. **130/130** (app53, engine32, math5, render24, scene10, storage6). No lint warnings. Two temporary tests (math + actual editor) passed via cargo test --offline -j2 -p drawcraft_math -p drawcraft_app review_b22 -- --nocapture --test-threads=1. Built-in tests verify same metrics, actual contrasting checkbox ink, no separate interactive state, both completion templates, valid LaTeX templates, typing/accept/Escape/pointer and ordinary prose. No real native clipboard/focus/monitor or release timing. Worktree removed and active git status unchanged. 
B22-01/02 should be addressed if reproduced on release baseline; B22-03/04 polish and confirmed user preference. 


## Branch 23 — Library (`feat/23-library`)

**Reviewed:** `5be4208b70d4f3c0f988e01dc6ef26a3e758674b`, exact parent `033d0bf` (NOT `8c91249`), merge base with branch01 `aeaaeee`. 16 files +1166/-12. Dot historical review; isolated worktree and separate cache; active checkout untouched.

### Carry-forward

92 prior IDs: 84 OPEN, six PARTIAL, two NOT VERIFIED (B22-01/03 checkbox-specific changes absent, not fixed). Source/diff carry-forward, not individually repro-tested unchanged bugs. B02-07 tests expanded and scoped lint clean; other six PARTIAL state unchanged. Library adds keyboard focus checks for history and context hit exclusion; earlier B-02/03/06, B02-04/05 and B15-05 not resolved, new panel viewport issues below. B12-01 loader still opens before metadata; new library startup variant. B12-04 atomic writer extracted, former cap after complete write remains. B20-01 group order comparison unchanged; copying remaps memberships in existing order. B22-02/04 code unchanged from autocomplete commit. Other B/P/M carry forward; B22 checkbox-specific observations not inherited. 

### New findings

| ID | Reported severity | Finding | Branch 23 | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|---|
| B23-01 | High | Concurrent Library writers silently overwrite other windows' additions/deletions | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B23-02 | High | Loading a named pipe as Library can block application startup | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B23-03 | Medium | Library panel minimum dimensions overflow small windows | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B23-01 — Lost update (reproduced).** storage/library.rs:38–93, app/library_panel.rs:22–44,159–178,432–435. Each panel loads once, saves its entire snapshot atomically without lock/reload. Temporary file loaded A and B from [base], saved A addition then B addition; final names [base,B], A lost. Atomic replace protects bytes, not stale snapshots. Serialize mutations across processes, reload catalog under lock and guard stale item identity; no manual repair. Known future branch26 issue, originating path here.
- **B23-02 — Startup FIFO (reproduced storage path; related B12-01).** library.rs:41–58 opens file before type check; panel default:24–28 synchronously loads during app construction main.rs:215. Disposable FIFO read blocked >150ms, writer opened to release and joined reader; load then returned error. No live UI startup launched with FIFO. Reject special files before potentially blocking open and verify descriptor, consider graceful startup failure. Distinct new catalog entry path.
- **B23-03 — Bounds (source-confirmed).** library_panel.rs:57–79 uses WIDTH.min(screen.width()-48) negative below 48pt; height max(HEADER+PAD) can exceed available short window. Context popup:148–154 upper-bound only, may start left/top offscreen. Reuse feasible viewport bounds/scroll controls. Visual behavior not tested live.

### P/M and verified behavior

- B23-P01 source-derived: fragment clones entire scene and removes non-selected members one at a time (scene/library.rs:7–20), append clones destination and validates entire result; library::save clones entire item vector and serializes all fragments, UI store runs synchronously. Thumbnail cache keyed by item index/theme and cleared after save; no measured latency, profile realistic catalogs before rewriting.
- B23-M01: shipped tests exact catalog roundtrip, validated legacy migration, corrupt input rejection, editable grouped fragment remap/new IDs and text/wrap preservation, undoable insertion/context panel tests. Flat group model; no new group IDs. No actual multi-window GUI, migration race or large catalog benchmark; focus/keyboard/naming/scroll details source-reviewed, not all UI gestures reproduced.
- Scoped fmt/Clippy --offline --all-targets -j2 and tests --offline -j2 (scene/engine/render/storage/math/app) exit0 before/after; **131/131** app54 engine33 math3 render23 scene11 storage7, strict warning-free scoped lint. Temporary `cargo test --offline -p drawcraft_storage -j2 review_b23 -- --nocapture --test-threads=1` exit0 (1 test). Clean worktree removed; active status unchanged. No actual user's Library read or modified. 
- B23-01/02 release blockers pending release-baseline validation, B23-03 layout issue; permission preservation separate user-deferred concern.


## Branch 24 — Export (`feat/24-export`)

**Reviewed:** `a1a6187d7eb80153dc735604e540d175458316f0`; parent `5be4208`, branch01 base `aeaaeee`, 14 files +1427/-261. Dot review in detached worktree. Scoped checks, disposable path/raster probe, clean rerun and worktree removed.

### Carry-forward

95 prior: 87 OPEN, six PARTIAL, two NOT VERIFIED (checkbox-specific B22-01/03 absent from ancestry). No status changes. Renderer refactor shares vector paths and text visit_layout; B05/13/15 alignment, fallback, rotated editing, opacity parity issues remain on prior code paths; exported shapes use committed path, not selected-overlay GPU path, so existing mismatches not automatically fixed. B21-01 fit guard contains('$') and B21-02 explicit black remain, now extend SVG. B03-04 thick strokes/overhang related new export crop. B12-04 historical cap/write/validation persists. B02-07 more tests and lint clean; six PARTIAL retained. B23-01/02 library stale writer/FIFO unresolved. Main adds export controls/dialog; selection, existing modal and UI issues source-carried. Other prior P/M unchanged except new export path/cost; no retest of every unchanged old finding.

### New findings

| ID | Reported severity | Finding | Branch 24 | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|---|
| B24-01 | High | Export bounds crop thick miter/stroke ink | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B24-02 | Medium | Atomic export silently replaces symbolic link destination | OPEN | OPEN | OPEN | OPEN | PARTIAL | PARTIAL | PARTIAL | NOT VERIFIED |
| B24-03 | Low | Vector SVG unnecessarily constrained by raster dimension/pixel limits | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B24-01 — Lost visible ink.** render/vector_export.rs:16–23 calls rotated_extent (render/lib.rs:420–437), bounding rotated rectangle + fixed 32pt padding rather than actual styled paths/stroke extrema. Tested triangle 100×175 width32 at density1, export bounds [-32,-32]–[132,207]; 16 nontransparent pixels on top row, expanding by 40pt recovered **224 pixels above crop**. PNG confirmed, SVG shares viewBox by source. Compute actual stroked/rough/arrow/rotated extent (including miter), not arbitrary fixed padding. Test across scale and styles. 
- **B24-02 — Destination symlink.** export/lib.rs:207–239 writes temp then rename over path without recognizing symlinks; actual disposable out.png symlink replaced by PNG, target bytes unchanged. User expects explicit replacement behavior; refuse or explicitly resolve/link-preserving policy before write. UI confirmation path: export_panel.rs:68–81 uses path.exists() only when extension normalization changes; check-to-rename race/dangling links by source, not real dialog reproduced. Related later CLI hardening, verify separately.
- **B24-03 — SVG scale bounds.** export/lib.rs:65–79,142–154 SVG calls same raster size() even without raster allocation. 20000×20 rectangle SVG rejected (16384 side limit). Raster limits legitimate resource protection; vector-only could export within finite logical size without raster allocation, confirm product limits rather than remove guard blindly.

### P/M verification

- B24-P01 source: PNG builds whole pixmap, optional second background pixmap, demultiplied RGBA Vec and encoded Vec, optional native encode/base64 metadata; SVG builds entire string incl image and equation vectors. Peak RAM unmeasured; benchmark realistic selected scenes before changing. preview raster synchronous and cached by background/theme, export writing background thread. Preview won't prove SVG parity. 
- B24-M01: built-in PNG/SVG transparent 2x metadata, SVG decode dimensions and ink, selection-only and success closes panel/cancel retains options tests. No exact global SVG pixel parity, live file chooser/overwrite/OS packaging, or performance profiling. No PDF demanded. 
- Scoped fmt, Clippy --offline --all-targets -j2 and tests --offline -j2 (previous six + drawcraft_export) passed pre/post, **135/135** app57 engine33 export1 math3 render23 scene11 storage7, no lint warnings. Temporary `cargo test --offline -p drawcraft_export -j2 review_b24 -- --nocapture --test-threads=1` pass; stronger pixel crop test final pass. Active source untouched, no real user exports modified. 
- B24-01/02 release correctness/safety, B24-03 scope/polish. Existing failures remain pending latest baseline.


## Branch 25 — Linux Packaging (`feat/25-cross-platform-packaging`)

**Reviewed:** `5f24101248b3dc0c6ba7237a68065860ae47e9f2`; parent `a1a6187`; branch01 merge base `aeaaeee`. 31 files +415/-7, primarily packaging assets/scripts plus desktop_open/document_files/main. Dot isolated review; no installation or release.

### Carry-forward

98 prior: 90 OPEN, six PARTIAL, two NOT VERIFIED (noninherited checkbox items). Source/diff review: all unchanged tool/render/math/group/Library/export logic persists. B12-01 extends native shell-open to same blocking loader; canonicalize doesn't reject FIFO. B12-03 new OS request snapshots current editor before deciding open separately; existing modal UX unresolved. B02-07 two tests added, lint clean; six PARTIAL unchanged; B24-02 export dest unchanged. Earlier P/M carried forward, no new branch-wide rendering measurements. Linux-only scope respected.

### New findings

| ID | Reported severity | Finding | Branch 25 | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|---|
| B25-01 | Medium | Native-open accepts uppercase extension and alias but normal Save subsequently rejects path | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |
| B25-02 | Low | Spawned secondary window process not reaped by parent | OPEN | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B25-01 — Inconsistent accepted path.** desktop_open.rs:23–27 accepts .DRAWCRAFT case-insensitively; document_files.rs:181–188 canonicalizes path; choose_save:113–146 reuses opened path; storage::save demands exact lowercase extension. Disposable valid native file renamed UPPER.DRAWCRAFT opens; normal Save returns "Choose a filename ending in .drawcraft". Symlink alias.drawcraft to valid extensionless target opens/canonicalizes and same error. Expected saving opened valid native document preserves intended target, or explicit safe Save As; not silent failure after work. Fix normalize/check policy consistently without replacing aliases unintentionally. No live file chooser required for reproduced direct route.
- **B25-02 — Child lifecycle (source).** desktop_open.rs:41–47 spawns current binary and immediately discards Child without waiting; on Unix exited offspring may remain zombies until parent exits. No live secondary app spawned in review. Reap child processes asynchronously without blocking UI; low priority.

### Verification & limits

- **137/137 scoped tests** (app59, engine33, export1, math3, render23, scene11, storage7), fmt and Clippy --offline --all-targets -j2 exit0 pre/post, no warnings. Temporary `cargo test --offline -p drawcraft_app -j2 review_b25 -- --nocapture --test-threads=1` exit0 (1 test). Shipped shell-open test Unicode and missing path, request queue preserves names and rejects nonnative args.
- Ran bash syntax checks and desktop-file-validate. Built actual branch25 **debug executable** `cargo build --offline --locked -j2 -p drawcraft_app`, packaged using `DRAWCRAFT_DIST=<disposable> bash packaging/linux/package.sh --formats tar --bin-dir <review-cache>/debug`; `bash packaging/linux/verify.sh <tar>` passed isolated XDG MIME native drawing, separate document icon, desktop handler, ordinary JSON isolation. No live installation, release build, RPM/DEB generation (nfpm absent), package upgrade/uninstall, remote CI or double-click GUI tested. Do not claim install verified. No Windows/macOS work.
- B25-M01 source: package verification checks tar, not actual RPM/DEB dependencies/install/uninstall; workflow restricted to branch25, later release baseline needs explicit run. Maintained package version 0.1.0; no release/tag change authorized.
- B25-01 before stable release if present; B25-02 optional. Worktree and staged tar removed, active source untouched.


## Branch 26 — Adapted CBOR (`feat/26-cbor-document-format`)

**Reviewed:** `2299d2307bce6e88a5529043f9cc08e813e38650` plus `00839f1` from `5f24101`; 13 files +258/-90; merge base branch01 `aeaaeee`. Dot detached historical review. Selected implementation per FUTURE_CHECKLIST.md, alternative branch27 not chosen.

### Carry-forward

100 prior IDs: 91 OPEN, seven PARTIAL (new B12-04 PARTIAL), two NOT VERIFIED (noninherited B22-01/03). **B12-04 arbitrary 512MiB total cap/write-before-rejection part removed**, direct streaming read/write; legacy image hex decoder/memory/validation/render extremes not changed. B12-01, B23-01/02 rechecked with actual FIFO and stale writer; OPEN. B25-01 uppercase/alias normal save still checks lowercase; B24-02 export symlink unchanged. B12-P01 JSON overhead superseded by CBOR, image hex representation still doubles raw pixel bytes (scene/image.rs serializer unchanged), catalog clones on save. B02-07 improved tests lint remains clean, other previous partials unchanged. All other unchanged tool/render/history/math/group/export issues source-carried forward; no restesting every old issue. 

### New findings

| ID | Reported severity | Finding | Branch 26 | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|---|
| B26-01 | Medium | Structurally valid corrupted CBOR payload silently accepted (documented deferred integrity gap) | OPEN | OPEN | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B26-01 — Integrity.** storage/lib.rs:131–167 validates header/CBOR envelope/scene but no checksum. Saved actual synthetic text "sentinelhello", flipped one bit in the CBOR UTF-8 content, loaded successfully as "sentineliello"; structurally invalid trailing byte and truncation rejected. Expected corruption detection per FUTURE_CHECKLIST.md (not encryption). Add versioned streaming integrity check after scope approval; no arbitrary size cap. Known deferred, not a newly introduced checksum regression.

### Verification/P/M

- **Reproduced important carried defects:** stale CBOR catalog snapshots [base,A] then [base,B] final [base,B] (B23-01); actual disposable named-pipe native load blocked >150ms, unblocked by writer and joined (B12-01). Library uses same read_native so startup risk B23-02 remains source-confirmed; earlier catalog FIFO directly reproduced. Save to existing directory returns error, directory preserved; not a full disk/power-loss test. 
- B26-P01: streamed native write uses BufWriter, FallibleBuffer only in-memory encode; no fixed cap. Existing documented prior benchmark 603,980,855 bytes exact 11 objects, not rerun (large resource cost). Encode metadata Base64 PNG/SVG native CBOR tested by shipped test; image hex still retained (not native binary packed RGBA). Existing checklist explicitly defers parent dir sync/power loss, corrupt valid data, resource exhaustion and concurrency. Permission preservation explicitly user-deferred; no new changes.
- Scoped fmt, Clippy --offline --all-targets -j2 and tests --offline -j2 across seven implemented crates exit0 pre/post, no lint warnings. **138/138** app59 engine33 export1 math3 render23 scene11 storage8. Temporary `cargo test --offline -p drawcraft_storage -j2 review_b26 -- --nocapture --test-threads=1` exit0, one probe (temporary test unused-import warning only). No fresh large-file/RSS, native GUI file association or sudden power-loss test; historical checklist evidence not misattributed. Worktree removed, active git status preserved.
- Prioritize blocking special paths and stale catalog data loss before stable release, integrity work scoped separately. 


## Branch 27 — Experimental CBOR Rewrite (`feat/27-cbor-storage-rewrite`)

**Scope:** committed branch tip `5f24101248b3dc0c6ba7237a68065860ae47e9f2` is identical to branch25. No branch27 commits. Separate experimental worktree contains uncommitted rewrite; reviewed its copied snapshot based on branch25 (12 modified files and untracked atomic.rs/codec.rs). Tracked diff SHA256 `3b92d1cd5db1be1abf8d1c3854e1f212bb62060fcda68f78d39b9f509299817f`, atomic.rs `14001e96d7a93b5cb01b5eb0d2e997891e9e9fa67ae6f6da587d796531e7010d`, codec.rs `989772bea9f38a59cbd8ff2116f3ddb4e6c7c0d3eaa2d45dbbc3d9400c17d376`. Verified original experiment hashes and active checkout unchanged. **Not selected and not inherited by branch28.** Columns for branch27 describe this isolated snapshot, not a commit; exact source stored locally in original worktree.

### Carry-forward

101 prior IDs: 92 OPEN, seven PARTIAL, two NOT VERIFIED (checkbox absent). Adapted branch26 not ancestor; B12-04 remains PARTIAL in rewrite for *different reason*: rejects total size during encoding/pre-read rather than after oversized temp write, but reintroduces hard cap contrary to product requirement; CBOR hex pixels still unchanged. B26-01 integrity gap source remains (read validates header/CBOR/trailing/scene, no checksum). B12-01/B23-02 codec.rs:39–43 opens before type checks (source), B23-01 full stale catalog saves unchanged although borrowed catalog avoids clone. B25-01 existing document path still requires lowercase extension (lib.rs:41–53), other P/M and  prior findings source-carried from branch25. Document coordinator rewritten on experiment; original editor timing, busy routing and validation problems not established fixed by that change.

### New experimental finding

| ID | Reported severity | Finding | Branch 27 | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|---|
| B27-01 | High | Full-file preallocation/buffering and hard 512MiB ceiling in abandoned rewrite | OPEN | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED | NOT VERIFIED |

- **B27-01** codec.rs:12–34,39–59. BoundedBytes owns entire encoded document, Vec::with_capacity(meta.len()) then read_to_end before decode, unlike selected streaming implementation. Total size ceiling verified using a **sparse** disposable file length 536,870,913 bytes, load fails immediately "Not a regular DrawCraft file, or file exceeds 512 MiB". No giant allocation/write executed; size rejection happens before decode, not proof of valid >512MiB document failure beyond source. Earlier actual large adapted benchmark in FUTURE_CHECKLIST. User explicitly rejected cap; this is experimental branch only, no release fix required because branch abandoned. Separate whole-buffer and cap regression linked B12-04 rather than introducing new release baseline requirement.

### P/M and checks

- B27-P01 source: borrowed catalog avoids cloning all items; integrated codec/atomic module separation clearer but byte buffer/read preallocation (not fallible) adds RAM pressure. No new large-file or RSS timing; earlier comparison favored adapted branch26. 
- Snapshot fmt, Clippy --offline --all-targets -j2 and tests --offline -j2 seven crates pre/post exit0, **137/137** app59 engine33 export1 math3 render23 scene11 storage7, strict lint clean. Temporary `cargo test --offline -p drawcraft_storage -j2 review_b27 -- --nocapture --test-threads=1` exit0. Removed only isolated copy, verified exact original tracked/untracked snapshot hashes, active checkout untouched. 
- Branch27 is a rejected comparison experiment. Do not merge or fix it as part of release.


## Branch 28 — CLI (`feat/28-cli`)

**Reviewed:** `c8e033c62d33e963bc520c554ce67ca27c287646` including `fbd95ac`, base `2299d23` (adapted CBOR), 20 files +1479/-22. Branch01 merge base `aeaaeee`. Dot review both commits in detached worktree. Branch27 experiment NOT inherited.

### Carry-forward

102 prior: 91 OPEN, eight PARTIAL (B24-02 newly PARTIAL), three NOT VERIFIED (B22-01/03 and B27-01 noninherited). B12-04 PARTIAL adapted streaming/no arbitrary cap retained. **B24-02 PARTIAL** CLI new/export checks symlink_metadata and no-force atomic link publication; existing CLI edits follow canonical alias and lock, shipped real integration tests confirm. Desktop export still uses replacement path (unfixed), forced CLI race between check and publication remains source concern. B12-01 desktop FIFO remains; CLI editing rejects pre-open, but inspect/export bypass check (new B28-01). B23-01/02, B26-01 integrity, B25-01 desktop unchanged. B20-01 comparison still ordered; explicit group command shares rules, group select via member order unchanged. B02-07 more tests/strict lint clean. Remaining prior issues in unchanged UI/render/editor/scene paths source carry-forward, not individually retested. Prior P/M unchanged except new CLI transaction path; no performance benchmark comparable to GPU app.

### New findings

| ID | Reported severity | Finding | Branch 28 | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|---|
| B28-01 | High | CLI inspect and export block on FIFO despite edit rejecting it | OPEN | OPEN | OPEN | NOT VERIFIED |
| B28-02 | Medium | FIFO at persistent CLI lock path blocks supposedly fail-fast writer | OPEN | OPEN | OPEN | NOT VERIFIED |

- **B28-01 — Read-only file handling.** cli/main.rs:527–528,612–614 directly call storage::load; edit:537–542 calls files::existing_drawing (files.rs:23–32) before load. Actual subprocess tests with disposable FIFO: inspect and export still running after 500ms; edit exits nonzero promptly. Killed/reaped only temporary blocked processes. Same storage root B12-01, new CLI routes. Validate regular file consistently, ideally nonblocking open + descriptor check to close race; no weakening of valid files. No production fix.
- **B28-02 — Lock path.** files.rs:38–56 opens stable lock file with write/create before try_lock; existing FIFO can block open. Created regular native drawing, replaced its disposable lock file with FIFO, actual edit still blocked after500ms, killed/reaped; drawing unchanged 0 objects. Expected prompt error not indefinite wait. Ensure lock inode regular/nonblocking before attempting OS lock, preserve stable inode and no-truncate semantics.

### Verification/P/M/Maintenance

- Scoped fmt, Clippy --offline --all-targets -j2 and tests --offline -j2 (eight implemented crates inc CLI/export/math) exit0 pre/post, no warnings, **145/145** app59 CLI integration6 engine33 export1 math3 render23 scene11 storage9 (CLI unit0). Temporary `cargo test --offline -p drawcraft_cli -j2 review_b28 -- --nocapture --test-threads=1` exit0. Shipped real integration tests cover actual commands/exports, atomic failed batch, invalid input, concurrent cooperating writers, symlink edit/no-clobber and closed stdout after successful save. Existing ISSUES.md previously marks four CLI issues fixed; verified tests pass, not a desktop sync fix. 
- B28-P01 source: apply loads once, saves once, but individual engine edits still clone history snapshots (up to100), large scripts and output/CBOR parsing resource limits not profiled. Lock avoids cooperating CLI lost updates; desktop/external writer not coordinated (explicit documented limitation). No package install, actual huge batch resource profiling, live GUI or release benchmark. 
- B28-01/02 correct fail-fast contract before stable release, previous data integrity risks retained. Clean worktree removed, no active source changes.


## Branch 29 — Smart Connectors (`feat/29-smart-connectors`)

**Reviewed:** `6cc632f8bd5b2298f19faa9c90500e0643b8119a`, both bbced5c and 6cc632f, base `c8e033c62d33e963bc520c554ce67ca27c287646`; branch01 merge base aeaaeeed4aebf6e1d1cf632ce213aa3d0f14babe; full diff 12 files +885/-27.

### Carry-forward
104 prior IDs: 93 OPEN, eight PARTIAL, three NOT VERIFIED. Connector-aware movement now refreshes endpoint geometry after selected bodies move; no solution to B19-01/02 or B20-02 (multi-move still advances full revision, group metadata still invalidates). B16 screen fixed snap at 12 points does not establish a fix to unrelated hit-testing; B14-04 remains partial. B24-02 remains partial, CLI protections unchanged; B28 FIFO paths unchanged. B22-01/03 still absent and B27-01 noninherited. Remaining earlier paths unchanged across diff, source carry-forward, not individually reproduced. No new demand for markers (magnetic-only approved).

### New findings

| ID | Reported severity | Finding | Branch 29 | Branch 30 | Release baseline |
|---|---|---|---|---|---|
| B29-01 | Medium | Collapsed attached arrow survives deletion of both targets as effectively invisible free object | OPEN | OPEN | NOT VERIFIED |
| B29-02 | Medium | Native validation accepts mismatched bound arrow geometry and target anchor | OPEN | OPEN | NOT VERIFIED |

- **B29-01 (reproduced)** scene/connectors.rs:252–263, scene/validation.rs:61–65. Actual engine setup with two attached targets; move second target so endpoints coincide, delete both targets. Arrow remains with attachment pair None/None, endpoints (100,50) and (100,50.000000000000014), and scene validates. Expected deliberate removal/recovery of now-unattached zero-length path, not effectively invisible free arrow. Keep collapse when targets overlap; define policy for final detachment and preserve history. This is distinct from approved freeze of normal-length paths.
- **B29-02 (reproduced validation API)** connectors.rs:266–278 only checks referenced target/anchor validity, not correspondence to stored geometry. Using actual scene API to move bound rectangle without refreshing yields a valid scene with unchanged arrow endpoints; first refresh jumps. Native load uses this validator; malformed or externally authored geometry can be inconsistent on open. Not a reproduction of corruption during normal engine edits. Either normalize bound geometry at load or reject mismatches with stable tolerance; test storage decode and free endpoints.

### P/M and checks
- B29-P01 source: each connected refresh indexes all shapes and resolves all attachments, allocates changed paths; moving a target can invalidate stationary layers. Snap scans all shapes twice during arrow preview, ellipse projection bounded at 44 iterations after near bounds check. No fresh performance timing; neither this complexity nor existing tests demonstrate FPS.
- Scoped cargo fmt --check, cargo clippy --offline --all-targets -j2, cargo test --offline -j2 for app/CLI/engine/export/math/render/scene/storage pre/post exit0, **156/156** (60 app, 7 CLI integration, 40 engine, 1 export, 3 math, 23 render, 13 scene, 9 storage). Shipped tests cover magnet snap/release at 50/100/200%, rectangle perimeter, ellipse/rotation, triangle, endpoint cancel, delete/undo, group motion and copying/remapping. Temporary `cargo test --offline -p drawcraft_engine -j2 review_b29 -- --nocapture --test-threads=1`: first compilation error due to disposable test importing kurbo directly; corrected to Point delta, both probes pass. Restored probe file, clean rerun, removed worktree. Active production diff unchanged.
- No native visual or throughput benchmark; existing high-priority data/history/path defects not resolved by this milestone.


## Branch 30 — Responsiveness (`perf/30-responsiveness`)

**Reviewed:** current tracked working-tree snapshot of `6091dcd566ecfa3c15ffec0bdc06442a59569f54` (checkbox/readiness cherry-pick, parent `6cc632f8bd5b2298f19faa9c90500e0643b8119a`). Branch01 merge base `aeaaeeed4aebf6e1d1cf632ce213aa3d0f14babe`. Committed diff: five files +185/-6, exact checkbox implementation matching branch22. Uncommitted actual performance changes: ISSUES.md, interaction_overlay.rs and shape_canvas.rs (three files +250/-10); exact tracked binary diff SHA256 `73415782bb1dafd2efa3e259165557f967cdeb9ad1896944b9789204533bb0d3`. Reviewed both in a disposable detached snapshot; no active source edits.

### Carry-forward (all 106 IDs, current snapshot)
- Newly **PARTIAL B07-02, B19-01, B19-02, B20-02**: verified no texture uploads on simple geometry first/canceled draft, selection/deselection, multi-object motion, or metadata-only group/ungroup; mixed content still re-rasterizes each operation. Engine revision semantics unchanged (multi_selection.rs:92 onward, engine/lib.rs:625–645, 693 onward). B06-04 and prior performance observations now improved for simple geometry, not for all content. B02-P01 historic full-canvas cost now bypassed for simple geometry. Prior B15-P01/B18-P01 property lag not measured separately in this snapshot, B19-P01 algorithmic complexity unchanged.
- **B22-01 and B22-03 return to OPEN:** exact branch22 checkbox payload restored; math/lib.rs:112–120 matches only cb{0}/cb{1}, completion.rs contains restored checkbox templates/order; source unchanged from branch22. B22-02/04 still OPEN. B27-01 remains NOT VERIFIED/not applicable because abandoned rewrite is outside current ancestry.
- **Reproduced B11-01 on current snapshot:** headless actual ShapeCanvas history_action(true) with redo available and a dirty text editor commits the new edit and discards redo. Rectangle formerly undone is not restored and redo disappears. shape_canvas.rs:450–461. Existing high-severity finding, not new.
- **Reproduced invalid geometry B-01 on current snapshot:** toolbar_layout(main.rs:355–389), forced widths 32 and 48 yield title panel heights -1.090908 and 0. App sets minimum native size (main.rs:1147), but forced viewport fallback remains invalid. Not a rerun of full panic or a claim that ordinary native resize crashes.
- B05-03 shared widget identity still source-confirmed (text_editor.rs:173–176 canvas-text-edit), B11-02 prior table editor path unchanged; B12-01/B23-02 storage File::open before metadata (storage/lib.rs:174–179, library.rs:37 onward), B23-01 snapshot-save catalog unchanged; B28-01 CLI inspect/export invoke load directly (main.rs:537,621) and B28-02 lock open before try_lock (files.rs:38–56). Previously reproduced at branches26/28, unchanged source paths in branch29/30; not rerun on current snapshot. B24-01 thick export clipping and B24-02 desktop output replacement unchanged; B26-01 integrity remains deferred.
- B14-02/06 text/table navigation still caches local density across camera-only changes, falls back on editor/draft; B15-04 renderer parity remains, now more important because simple committed geometry uses the vector renderer continuously. B09-01 input hit/fast sweep logic unchanged; eraser paint fix does not fix sweep geometry. B14-04 retains partial; no claim new zoom or hit-testing fix. B29-01/02 source unchanged.
- All other IDs and P/M observations source-carried from prior branch unless stated; the focused final delta does not modify their underlying validators/UI/engine/storage routes. Historical OPEN is not a claim of a freshly reproduced failure; current branch column is the carry-forward assessment. The separate Release baseline column stays NOT VERIFIED until a formally selected frozen release candidate and individual verification; this working snapshot is not a tagged candidate.

### Measured verification (debug CPU, not displayed frame rate)

Fedora laptop, 1280×800, warm headless egui UI + tessellation, no native GPU submission or compositor. Explicitly reran two shipped ignored performance tests:
| Scenario | Samples | Current CPU mean | Pixels uploaded |
|---|---:|---:|---:|
| 30 rectangles selection/deselection | 36 | 0.13 ms | 0 |
| First line preview | 8 | 0.11 ms | 0 |
| Pan across cache boundaries | 12 | 0.04 ms | 0 |
| Eraser | 10 | 0.44 ms | 0 |

Existing ISSUES.md prior baseline means respectively 108.02, 67.51, 64.49, 71.12 ms; that baseline is prior recorded evidence, not newly rerun. Shipped eraser probe asserts marks do not mutate the scene during drag and one undo restores original.

New disposable benchmark compared 15 rectangles alone versus same 15 plus a text object with inline math, 3×3 table with math cell, and a 16×16 image. Five movement samples, one sample per other operation, repeated once. Second run:
| Operation | Simple CPU ms | Mixed CPU ms | Mixed uploaded pixels |
|---|---:|---:|---:|
| Marquee complete | 0.55 | 86.62 | 2,304,000 |
| Multi-object movement (mean, 5) | 0.46 | 82.34 | 11,520,000 total |
| Group | 0.48 | 80.66 | 2,304,000 |
| Ungroup | 0.45 | 80.44 | 2,304,000 |
| Deselect | 0.45 | 80.34 | 2,304,000 |
| First preview | 0.49 | 80.37 | 2,304,000 |
| Cancel preview | 0.43 | 80.48 | 2,304,000 |
| Eraser mark | 1.72 | 80.98 | 2,304,000 |

Simple zero uploaded pixels throughout. First mixed run movement 80.96ms, Group80.23ms, Ungroup80.36ms, other operations 80–86ms. This independently confirms the remaining bottleneck; it is NOT an advertised 2x or FPS measure. Real input latency, GPU render quality, memory and very dense drawings remain unmeasured.

### New findings / P/M
No genuinely distinct new defect ID established on branch30. Existing B07-01/B15-04 vector/raster parity observations now apply to committed simple scenes permanently, not just navigation; validate roughness, joins, translucent overlays and export visual parity before declaring polish complete. B30-P01: intentional vector-only path loops all visible/simple shapes and recreates geometry every repaint rather than amortizing a stable raster; may trade large static scene performance for responsiveness. No dense-scene measurement, not asserted as a defect. Mixed scenes remain raster bottleneck measured above. B30-M01: two ignored benchmarks and comments are present; no production source changes made in review.

### Checks and cleanup
- Scoped `cargo fmt --check` and `cargo clippy --offline --all-targets --message-format=short -j2`; `cargo test --offline -j2` for eight implemented crates (drawcraft_app, drawcraft_cli, drawcraft_engine, drawcraft_export, drawcraft_math, drawcraft_render, drawcraft_scene, drawcraft_storage), pre/post exit0, strict lint clean. **159 passed, 2 ignored** (app60 plus2 ignored, CLI integration7, engine40, export1, math5, render24, scene13, storage9). `cargo test --offline -p drawcraft_app -j2 measure_ -- --ignored --nocapture --test-threads=1` passed two ignored tests separately.
- `cargo test --offline -p drawcraft_app -j2 review_b30 -- --nocapture --test-threads=1`: one comparison test first run, then three probes (mixed comparison, tiny layout, dirty-editor history) all passed; these assertions intentionally document actual faulty behavior, not fixes. Restored exact snapshot and removed temporary worktree; active diff SHA256 unchanged. Linux only, no production fixes, commit, merge, push, actual installation, live GPU frame test or release.

## Final review synthesis — branches 01–30 complete

All numbered branches reviewed/logged in order (01–19 external reviews, 20–30 Dot reviews including rejected branch27 snapshot). Final ledger: **106 historical findings**, **93 OPEN, 12 PARTIAL, 1 NOT VERIFIED** on the branch30 carry-forward assessment; no full closure claimed. This is not 106 independently reproduced current-release bugs. Branch27 is a rejected experiment; its single defect is not a current release blocker. The two restored checkbox issues are again applicable. Evidence quality ranges from historical tests/source observations to reproduced current behavior. Baseline release column intentionally remains unassigned.

**1.0 priority:** data loss and lockups first: redo loss (B11-01 reproduced current), shared editor history B05-03, stale Library B23-01, special file blocks B12-01/B23-02/B28-01/02, native file preservation/validation/export clipping B24-01/02. Guard forced tiny viewport B-01 (current invalid layout reproduced), then major editing/selection/table/format issues. Mixed canvas lag B19-01/02 and B20-02 remains ~80ms CPU in modest mixed scene, even though simple geometry became very fast. Correctness first; recheck only relevant fixes on selected release baseline with native smoke test, actual save/open/export and strict lint/tests. Lower priority: polish, icon accessibility improvements, rare extreme geometry, visual parity and algorithmic tuning; accessibility gaps remain user-impacting, not automatically optional for every distribution. No new features, settings revival, or unapproved architectural changes. Do not release stable 1.0 solely because the test suite is green.

## Branch 31 — Release stability (repair ledger)

The historical branch columns remain evidence, not a release certification. Fixes are verified against this integrated branch, with new tests and explicit limitations.

| IDs | Branch 31 status | Evidence |
|---|---|---|
| B12-01, B23-02, B28-01, B28-02 | PARTIAL | Shared native loader and CLI lock path reject existing named pipes before opening. Regression tests exercise actual CLI inspect/export/edit and Library/native load, including preservation of drawing. 18 scoped tests and strict Clippy pass. A hostile concurrent replacement between metadata and open can still race; no new dependency introduced. |
| B11-01 | FIXED (text path reproduced) | Document history buttons match keyboard scope and cannot commit or discard a live editor; a press on the disabled panel does not become an outside-click commit. New real egui text regression preserves draft and redo. Table guard shares the same policy; additional table-specific regression pending. |
| B23-01 | FIXED (cooperating windows) | Library mutations load the latest catalog within a stable fail-fast write lock, apply one add/delete, then atomically save; stale indices identify entries by content. Preserve pending add on failure. Actual storage regression preserves two additions/deletion and tests lock contention/retry. CLI reuses shared locking code. External uncoordinated writes remain outside the contract. |
| B-01 | PARTIAL | Reproduced negative panels at 1pt width on branch 31 before editing. Responsive margin and height budget now maintain positive contained toolbar geometry at widths 1/16/32/48/49/80; invalid zero-size surfaces skip interaction/painting. All app tests pass. Full native forced-window visual and panic reproduction not rerun; other narrow-panel layout IDs remain open. |
| B05-03 | FIXED (headless editor) | Reproduced Ctrl+Z leaking SecretFirst changed into a new text editor; reset native widget edit state exactly once on initial paint. Actual egui event regression passes; existing live editing and autocomplete tests pass. |
| B11-02 | FIXED for reproduced transaction sequence; cell widget identity source-fixed | Reproduced unrelated note removal during undo. History recorder now splits a pending cell edit at any other completed document mutation's before-state. New engine test proves three independent undo steps. Reopened/reused table cell resets native widget state on first paint. App/engine suite and strict lint pass; direct cell widget reuse probe pending. |
| B24-01 | FIXED for reproduced clipping | Actual triangle PNG at density1 had 14,976 ink pixels vs expanded reference 15,200 (224 missing). Export bounds now union actual vector stroke path and transform with existing content margin, rounded outward for antialias coverage. New regression compares complete raster ink at 1x/2x/3x. SVG shares corrected bounds; extreme non-vector content not independently tested. |
| B24-02 | PARTIAL | Shared atomic publication refuses nonregular destination entries before rename. Direct desktop-export symlink test now preserves both link and target; prior CLI checks and exclusive creation unchanged. Hostile replacement precisely between metadata and rename remains a race. |
| B25-01 | FIXED | Reproduced native Save rejecting uppercase and suffixless canonical alias targets. Native suffix is now case-insensitive, and unusual existing paths may be replaced only if their native content validates. Actual open/choose_save test verifies both files and preservation of alias link. |
| B20-01 | FIXED | Reproduced reversed selection order failing group recognition. Fast ordered comparison plus unordered membership check for valid reordered groups; ungroup and undo verified. |
| B23-01 follow-up | Verified | One parallel test run exposed a transient write lock after a completed operation, consistent with forked descriptor inheritance during the concurrent FIFO fixture. Explicitly unlock after Library transaction; subsequent full storage/app/engine run passed. |
| B19-02, B20-02 | FIXED for reproduced metadata-only mixed path | Before: 2,304,000 pixels uploaded after each of marquee completion, group, ungroup and deselection. After: zero for all four using the same actual mixed-content headless canvas. Selection/group membership no longer increments committed-ink revision; grouping records document history without refreshing unchanged geometry. |
| B18-01 | PARTIAL | Reproduced exact white choice leaving unfilled object None. Removed redundant picker applied-color equality check; completed choice writes Some(white), normal shared style comparison ignores true no-ops. Actual pointer regression and existing commit-on-release tests pass. Live property color preview remains open. |
| B19-01 | PARTIAL (live motion fixed) | Same 18-object mixed fixture before: five move CPU frames 88.96/86.02/83.31/84.46/83.19ms, 11,520,000 pixels uploaded. After: 0.185/0.094/0.085/0.082/0.080ms, zero uploaded. Existing ordered navigation painter uses press-time revision/local textures for rigid translation; current vectors/positions and actual document revisions preserved. Warmup 14.84ms/94,108 pixels, final-quality release 89.96ms/2,304,000 pixels once; release latency and GPU/visual parity still need work. Undo restored exact original scene. |
| B15-01 | FIXED (shared committed layout) | Parley alignment was set after break_all_lines, contrary to its API contract. Set before initial and repeated line breaking. Corrected regression checks actual line offset (not coordinate-space minimum) for left/center/right in unwrapped and constrained text, including changed wrap. Renderer/app tests pass; visual native editor parity still needs acceptance. |
| B15-02 | FIXED (format operation) | Reproduced rotated text anchor shifting from (170,70) to (240,40). Compensate new bounds center via existing table rotation policy; regression verifies world anchor and exact undo. |
| B04-02 | PARTIAL | Reproduced NaN mesh vertices when projected f32 points coincide; deduplicate only consecutive projected points at shared styled-path boundary, reject nonfinite screen coordinates including pen caps, and retain valid neighboring segments. Headless tessellation regression and 68 app tests pass. Historic live/raster join/blending parity remains open. |
| B02-02 | FIXED (desktop area creation) | Actual 0.5×0.5-point pointer drag created specks before; reject accidental sub-2-point area-shape gesture before scene commit at 50/100/200% zoom. No objects or undo entries; genuine drag behavior and CLI precise geometry unchanged. |
| B22-02 | FIXED (shared completion) | Reproduced replacement string adding duplicate fraction arguments. When braces or a script already follow the caret, insert only the chosen control word; fresh commands keep full templates. Regression verifies fraction, partial fraction, and integral with existing scripts. Math/render/app tests and strict lint pass. |
| B16-01 | FIXED for reproduced high-zoom hit | Reproduced 500% click 20 screen points outside table captured by divider. Convert the 5px padding and 11px radius through existing SelectionMetrics at every engine hit-test entry. Regression asserts outside and inside high-zoom miss and normal-zoom hit. Table/scene/desktop tests pass; other small-table handle overlaps remain B16-02. |
| B06-01 | PARTIAL | Fixed invalid-viewport import loss by retaining the decoded result in its existing queue until the app has finite positive viewport geometry. Regression injects a decoded result, confirms minimized poll leaves it pending, and valid viewport consumes once. Ultra-thin image movement/handle overlap remains open. |
| B08-03 | PARTIAL | Reproduced a covered divider press during cell editing increasing table width by 50 world units. The editor now respects the existing occupied-panel rectangles before forwarding a divider press to the engine. Actual headless pointer regression and 71 app tests pass. One-frame editor close repaint remains open. |
| B12-03 | PARTIAL | Window-close request retained when document/modal coordinator rejects it as busy; consumed only when the existing close action is accepted. Regression holds a notice, clears it, and verifies queued Close worker completes without real window closure. Active editor preservation on canceled New/Open and modal keyboard behavior remain open. |
| B29-02 | FIXED | Reproduced stale arrow geometry validating after a target moved without connector refresh. Validation now compares bound path endpoints against saved target-local anchors with a floating-point tolerance, rejecting inconsistent content rather than jumping at first edit. Scene/engine/storage and CLI tests (77) passed. |
| B12-03 follow-up | PARTIAL, further addressed | Dirty checks now include standalone draft without committing it. New/Open/Close confirmation and canceled/failed open retain editor state; explicit Save still commits. Title/menu and history press do not dismiss drafts; modal suppresses editor action/focus and autocomplete input, Escape cancels confirmation. Actual headless pointer/modal-cancel regression and 73 app tests pass, strict lint clean. Save As cancellation still commits explicit save draft; native UI confirmation acceptance pending. |
| B05-01 | FIXED (no-op selection) | Reproduced unchanged edit returning with no selected ID. Restore existing text selection on no-op without changing ink revision or history. Regression verifies selected ID, unchanged revision and exact single undo. |
| B31-01 (new, fixed) | FIXED | While repairing text edits, source inspection exposed empty-text deletion removing only shape/text/wrap fields, leaving style/group payloads and invalid documents. Reuse Scene::remove_shape, verified by grouped/styled text deletion and scene validation. This is an additional finding, not included in the 106 historical IDs. |
| B08-02 | FIXED | Reproduced fixed corner moving from (200,200) to (272,200) after horizontal flip/clamp. Determine the side of the original fixed edge from the desired center in press-time local coordinates, then rotate the corrected center. New regression verifies 0° and 45°; engine/app tests pass. |
| B25-02 | PARTIAL (source fixed) | Secondary window's Child is now waited on asynchronously, instead of being dropped without reaping. No real secondary window spawned during the regression; existing desktop intake tests and lint pass. |
| B-02 | PARTIAL | Shared toolbar buttons, shape rows and grouping action now supply native WidgetInfo labels, enabled and selected state. Existing document-menu semantics retained. Other custom properties/picker controls still need accessibility recheck; no platform screen-reader run. |
| B-03 | PARTIAL | Reproduced shape-slot focus loss and no outline. Slot now uses stable identity across icon changes; main icon, shape-row and group controls draw focus outline in existing approved color. Headless focus/outline test and app suite pass; remaining custom property widgets still need verification. |
| B02-01, B04-01 | FIXED (reproduced body moves) | At 10% zoom, reproduced body click becoming a resize. External handle/edge hit regions no longer swallow the object's own interior. Engine regression verifies tiny rectangle, thin image and straight pen move by exact delta while original outline sizes remain unchanged. |
| B06-01 follow-up | FIXED for both reproduced paths | Previously retained queued minimized imports; the same shared interior hit fix now verifies thin-image body movement. |
| B16-02 | PARTIAL | Body priority and text editor's shared resize-handle hit test now exclude interior; selected-path vertex/midpoint overlap and actual text-caret low-zoom acceptance remain open. |
| B16-03 | PARTIAL | Reproduced line miss at 10% zoom. Shared topmost selection now uses five logical screen points for line/arrow/pen stroke proximity, preserving default headless and eraser behavior. Actual engine hit/miss test at 10/25/100/500% passes all three kinds. Midpoint drag threshold remains open pending click-vs-drag policy. |
| B02-03 | FIXED (selected gesture) | Reproduced Escape restoring bounds but losing selection. Active drag now cancels through shared history snapshot without deselection; idle Escape clears handles. Actual pointer and keyboard regression proves both steps. |
| B03-01 | FIXED | Reproduced body drag moving only one vertex on a short selected line. Cap overlapping vertex/midpoint hit radius by adjacent path length, leaving body-drag gaps while retaining displayed sizes and vertex priority. Real engine move test at 100% and 10% passes. |
| B16-02 follow-up | FIXED for all reproduced overlap cases | The shared interior priority and local path hit-spacing corrections now have explicit low-zoom text caret and midpoint tests in addition to tiny area, image, pen and selected line movement regressions. Actual native visual acceptance remains pending. |
| B03-02 | FIXED | Actual first miss plus second near click incorrectly inserted a midpoint. Track completed clicks on identical midpoint/shape identities, clear candidates for misses/drags, and use six logical screen points of native click slop. Actual headless tests verify first-miss no insertion and jittery true double-click exact single midpoint. |
| B16-03 follow-up | FIXED for reproduced cases | Midpoint drag threshold now uses screen-normalized native click slop in addition to previously verified line/arrow/pen selection distance. |
| B05-04 | FIXED | Reproduced cancellation frame retaining HiddenText(id) in raster key after editor closed. Resolve text/table edit transitions before scene paint, then draw only still-active overlays. Same-frame text and cell cancellation tests verify hidden keys cleared and original scene retained. |
| B08-03 follow-up | FIXED | Previous covered-divider correction plus same-frame cell repaint regression now cover both reported paths. |
| B08-01 | PARTIAL | Reproduced actual 90-degree cell interior click closing upright native editor. Dismissal now accepts either upright native input rect or actual rotated cell interior in local axes. Regression passes. Native upright edit presentation still differs from rotated final layout; no unapproved custom rotated text editor introduced. |
| B-04 | PARTIAL | Reproduced diagonal hover crossing closing shape popup. Single per-frame menu geometry protects full-width diagonal bridge, Down on focused stable shape slot opens alternatives and focuses first row, Escape closes and restores slot, modal clears popup. Headless hover/keyboard tests pass. Touch and forced-short-viewport layout still need native acceptance. |
| B02-04 | FIXED for reported hit regions | Popup bridge is included in occupied hit exclusion while visible and menu is computed once; bottom Zoom and History use separate actual painted rectangles so their transparent 12-point gap is ordinary canvas. Headless geometry tests pass. |
| B-05 | PARTIAL (source fixed) | Native egui theme explicitly starts light and follows DrawCraft toggle; eframe clear pass now matches canvas palette. Full app tests pass; native tooltip/popup visual parity still needs visual acceptance. |
| B-06 | FIXED for reproduced geometry | Forced 340pt width or 150pt height previously clipped/overlapped bottom panels; hide only when the compositor makes the two existing panels impossible to fit. Geometry regression verifies containment/nonoverlap; normal layout unchanged. |
| B-07 | FIXED (fallback chain) | Reproduced one-entry named Inter families. Retain Inter as primary and append existing proportional fallback fonts; real egui font-definition regression verifies all three named families. |
| B-08 | FIXED | Reproduced bare ellipsis in a 20pt title label. Increase minimum useful title budget before expanding menu panel and suppress ellipsis-only labels; regression passes. |
| B-09 | PARTIAL | Theme toggle now labels Sun as Light mode instead of Dark mode. Approved palette contrast and native minimum width not altered without design acceptance. |
| B17-01 | FIXED | Reproduced NaN grid UV at finite ±1e308 pan and texture allocation for zero-size viewport. Wrap coordinates before projecting to tile phase; validate viewport/camera/UV before allocation. Both headless cases and existing normal grid tests pass. |
| B24-03 | FIXED | Reproduced a 20,000-point-wide vector document failing the PNG pixel/side limit. SVG now validates finite positive vector extent independently; PNG retains allocation bounds. Actual export test verifies rejection for PNG and valid SVG paths. |
| B21-02 | FIXED | Reproduced explicit TeX black rendered as containing green ink. RaTeX's cached display list marks inherited ink with an internal alpha sentinel unavailable from TeX color syntax and replaces it before SVG; explicit black/red retain their own color and receive paragraph opacity. Real SVG regression passes. |
| B21-04 | FIXED | Reproduced adjacent inline dollars producing zero equations. Inside inline mode the first unescaped dollar closes it, leaving subsequent delimiter for next expression; autocomplete context follows same policy. Regression verifies adjacent inline and inline-then-display boxes. |
| B21-01 | FIXED | Reproduced currency dollar in legacy unwrapped box changing raster pixels from prior fitted text. Shared raster/SVG layout rule now recognizes actually parsed equations through existing paragraph cache, preserving legacy fitting for literal/unmatched dollars. Pixel-equality regression passes. |
| B22-03 | FIXED | Reproduced checkbox-first bare backslash menu and descriptive single-letter matches. Keep normal command order; first-letter search matches actual command prefixes only, longer queries retain descriptive search, exact cb still offers both states. Tests preserve older autocomplete requirements. |
| B22-04 | FIXED | Reproduced header-only autocomplete popup at 100×50 viewport. Suppress suggestions until at least one complete row fits; headless tiny viewport regression and normal popup tests pass. |
| B13-01 | FIXED | Reproduced 6pt unwrapped text jumping to 16pt on vertical-only corner motion. Preserve press-time geometry before applying the wrap-width floor; regression verifies unchanged width and wrap flag. |
| B13-03 | FIXED | Reproduced a top-edge cursor offering unsupported vertical text resize. Shared cursor and press targeting excludes vertical text edges; regression verifies neither path starts resize. Both engine and app suites pass (141 tests), strict lint clean. |
| B14-03 | FIXED (headless gesture path) | Modal/popup gate now discards native pinch factors instead of building an accumulated zoom. Native queue drains even on a zero-size frame. Five blocked 1.2× samples retain 100% and next allowed 1.5× reaches 150%; app tests and strict lint pass. Real Wayland/modal delivery remains a native acceptance check. |
| B09-01 | PARTIAL | Reproduced one fast eraser jump marking an object behind an occupied panel. Shared finite-segment panel check now breaks interpolation on movement/release, preserving hidden object. Existing ordinary multi-object sweep still passes. Cursor-radius and thin-object sampling mismatches remain. |
| B10-01 | FIXED | Reproduced fast laser jump with connected trail behind panel. Same finite-segment check breaks trail while retaining normal connected samples and fading. App/engine suites (141 tests) and strict lint pass. |
| B07-02 | FIXED (warm mixed canvas) | Reproduced one full-canvas texture upload on starting an arrow over an image. Drafts no longer advance the committed raster revision or switch its cache-key domain; only successfully committed shapes invalidate ink. Regression verifies zero uploads on begin, 100 drag samples, cancel and rejected line tap, then a real commit uploads. Existing area/selection/connector regressions and strict lint pass (141 tests). A cold selection-to-draft transition may still require the normal first stationary texture. |
| B18-02, B15-03 | PARTIAL | Reproduced actual HEX paste immediately modifying drawing color (red to green before Enter). Keep typed values as an uncommitted draft, commit a valid completed field, and suppress commit on Escape. Native widget regression verifies Enter accepts green and Escape discards typed blue. Slider release tests and 91 app tests pass; strict lint clean. Independent cross-control synchronization and other popup shortcuts remain to verify. |
| B18-05 | PARTIAL | Reproduced Ctrl+N starting a dirty-document confirmation while an ordinary property popup was open. File and history shortcut dispatch now shares the popup gate; native-popup and custom-picker tests pass, including ordinary Ctrl+N after dismissal. Outside-click selection semantics and native z-order remain unverified. |
| B15-03 follow-up | PARTIAL | Native combo popup now blocks drawing history alongside the custom picker. Native-widget HEX completion and slider-release transaction evidence is recorded above. Live preview performance remains separate. |
| B04-03 | INTENTIONAL | User-approved click-to-exit Pen is preserved. Existing app test pen_click_returns_to_select_without_adding_ink passes; headless storage support for a tap-dot does not mean desktop click semantics must change. |
| B26-01 | DEFERRED DESIGN | Existing FUTURE_CHECKLIST.md explicitly schedules streaming, versioned integrity checks. Introducing a checksum requires a format compatibility decision; native validation remains in force without an unapproved new format. |
| B13-04 | FIXED | Actual editor outline measured 32pt empty versus 24pt after typing one character. Empty outline now uses a measured normal line height rather than padded widget bounds, while the native input rectangle remains clickable. Regression verifies equal heights; 94 app tests and strict lint pass. |
| B06-02 | FIXED (reproduced import cases) | Verified huge finite vector export collapsed to 1px, a 16384×1 SVG stretched at bounded raster size, and extensionless SVG failed. Scale arithmetic now uses f64, uniform transform and bounded positive pixel extents; impossible aspect ratios return an explicit error rather than distorted pixels. Actual SVG parser accepts suffixless input after raster detection fails. Three new renderer regressions, 29 renderer and 94 app tests pass, strict lint clean. |
| B23-03 | FIXED (headless bounds; context guard source-confirmed) | Reproduced negative-width Library at 1pt surface. Clamp height to available space, omit the panel when the existing controls cannot fit, suppress the fixed-size context menu when too small and discard stale clipped menus after resize. Existing normal panel and scroll tests plus tiny geometry test pass (95 app tests, strict lint). Native visual check remains. |
| B14-01 | PARTIAL | Disposable Unix socket proves closed peer repeatedly reports positive poll with HUP. Worker now exits on terminal poll flags/fatal Wayland errors, permits shared-reader WouldBlock/interruption, and releases/rebinds pointer gesture objects on capability loss/reappearance. Regression checks actual HUP and transient/fatal classification; 96 app tests and strict lint pass. Idle poll interval preserved pending native compositor measurements; hardware rebind not exercised live. |
| B08-04 | PARTIAL | Reproduced horizontal zero-height table drag silently returning no shape. Shared preview/commit bounds now preserve approved tap defaults and apply existing minimum track sizes to both axes. Horizontal, vertical and tap tests verify exact preview/commit geometry plus undo/redo; 148 app/engine tests and strict lint pass. Direct low-level cell setter remains a construction primitive; engine measured editing is the normal mutation path. Other cell coverage remains. |
| B05-02 | PARTIAL | Reproduced rotated content edit moving world top-left from (170,70) to (220,20). Scene text update now shares the existing formatting reflow transform, preserving displayed origin and angle. Anchor plus undo/redo regression passes; app/engine/scene suites (165 tests) and strict lint pass. Native upright editing and cross-font layout differences remain. |
| B15-06 | PARTIAL | Reproduced nonfinite points for a 1e-200 ellipse. Kurbo's squared norm under/overflows; robust scalar hypot and component normalization preserve finite sketch points for 1e-200 and 1e200 bounds. Existing three-style deterministic/translation tests and 142 scene/render/app tests pass, strict lint clean. Approved small polygon jitter threshold unchanged. |
| B15-05 | PARTIAL | Reproduced an inverted 16×16 contextual panel and available-area extension into bottom controls. Shared Properties/Group bounds now reserve actual bottom toolbar, retain fixed control width and hide only if existing controls cannot fit. Active picker closes when its parent is unavailable. Tiny/short/normal viewport geometry and 97 app tests pass, strict lint clean. Pattern-to-gray design unchanged; native visual acceptance remains. |
| B14-05 | PARTIAL | Actual Space-over-handle frame produced ResizeNwSe rather than Grab; at 500% another Zoom+ started a new preview. Idle Space hover now owns navigation without stealing an existing pointer drag/release; equal clamped zoom leaves camera/origin and preview timer unchanged for buttons, reset and pinch. Regression verifies correct cursor and no-op plus real zoom. 99 app tests and strict lint pass. Decorative corner scaling/native visual acceptance unverified. |
| B10-02 | PARTIAL | Reproduced 1200 × 0.01pt samples evicting first trail point before fade. Retain movement only once accumulated distance reaches half a logical point; test preserves start and end within half a point and under 100 samples. Existing panel-break/fade tests pass. Stroke-joint visual overlap remains a presentation decision. |
| B09-02 | FIXED (coverage) | Added actual mixed text/image/pen UI sweep with Escape, focus loss and tool change, preserving all payloads; valid release deletes atomically and undo restores exact scene. Existing rectangle/panel sweep plus 101 app tests and strict lint pass. Intentional selection-on-tool-switch policy is not changed. |
| B02-07 | PARTIAL (maintenance/test coverage) | Replaced stale three-shape/rotation comments, confirmed Parley is used and scoped strict lint is clean. Native-open smoke no longer silently skips: it writes/reopens a disposable mixed-text CBOR fixture when no explicit path is supplied, validates exact scene and renders. Two separate benchmark tests remain explicitly ignored; other historical UI coverage tracked by their own IDs. |
| B03-03 | FIXED (API contract/coverage) | Shape::contains now documents primitive geometry only; scene-aware hit testing owns bent/freehand payloads. Current application/CLI use the scene-aware path. Actual L-path regression rejects phantom chord hit and finds actual leg. |
| B31-02 (new) | PARTIAL | Enabling real native-open smoke exposed egui panic: 1600×900 viewport plus overscan allocated 2400×1350 while backend limit was 2048. Shared RasterRegion now limits optional overscan first, uniformly reduces density only if viewport itself exceeds hardware limit, and validates cache reuse. 1600/3000pt bounds and actual native-open paint tests pass; 173 app/engine/scene tests, strict lint clean. Local object/image texture upload limits require separate verification. |
| B31-02 follow-up | FIXED (reproduced canvas/selection/navigation paths) | Reproduced direct egui panic selecting 3000×2 decoded image or 3004×104 text raster with limit 2048. Both selection and navigation now use the hardware-bounded display-only image copy and local text/table raster. Density rounding cannot allocate an extra pixel. Actual selected and navigation tests verify <=2048 texture sides and unchanged scene/source image. 104 app, 29 renderer tests and strict lint pass; other small fixed-size widget previews were not separately tested on artificially low limits. |
| B12-04 | PARTIAL | Existing no-total-file-cap CBOR design preserved. Reproduced constructor accepting channels greater than alpha and oversized declared images. Constructors now share the same image-specific dimensions/length validation as scene load; straight-alpha conversion performs one pass, premultiplied input validates actual channels. Hex decode accepts uppercase without changing serialized lowercase bytes. Hardware-bounded local render/rounding fixed in B31-02. 68 storage/scene/renderer/CLI tests and strict lint pass. Legacy hex string allocation remains by current file format; no arbitrary total-file cutoff or unapproved format migration added. |
| B17-02 | FIXED (palette/density geometry) | Reproduced supplied light minor palette RGB233,234,237 absent from texture. Use palette ink and generate the same normalized dashed pattern at actual display density, cache by palette and raster size, retain fixed 250pt repeat. Tests verify 200/250/500px ink and dash geometry; native visual acceptance remains. |
| B02-06 | PARTIAL | Current red styled object uses separate theme handle ink in actual CPU rendering (white/dark fill verified). Fractional-DPI raster projection uses actual texel/world extent; tested 801.3×602.7 at 1.25× exact physical scale. Arbitrary default-ink API still infers theme from its color; current desktop only supplies approved neutral light/dark palette. 106 app and 30 renderer tests pass; strict lint clean. |
| B18-03 | PARTIAL | Reproduced 800×320 picker bottom 349 clipping opacity and impossible tiny dimensions. Keep approved fixed extent only where it fits; lateral placement now tries above/below before existing narrow foreground fallback. Active picker anchor follows its actual swatch each frame and closes if swatch scrolls out. Tiny/normal bounds and 107 app tests pass, strict lint clean. For widths that cannot fit both panels at their approved sizes, the existing overlay fallback remains; changing that design needs acceptance. |
| B06-04 | PARTIAL | Actual math text resize reproduced new managed texture ID on every changed width (Managed(1) to Managed(2)). The selected local content now retains its handle for the same object/kind and updates pixels through TextureHandle::set. Three resized layouts preserve identity without freeing the handle; changed pixels still upload, and plain wrapped text retains its zero-local-bitmap path. 108 app tests pass; two ignored; strict Clippy clean. No claim of GPU frame-rate improvement or eliminated raster cost. |
| B11-03 | PARTIAL | Reproduced eager scene snapshot on empty-canvas marquee. Resolve the press first and snapshot only transform gestures; Escape checks marquee directly. Regression verifies no snapshot, identical scene, successful completion/cancel, and existing redo preserved. Transform snapshots remain necessary for the current connector and history implementation; rejected shape commits and no-op transform presses still clone. Full eight-crate fmt, 244 passing tests (two ignored), strict Clippy clean. |
| B31-03 (new) | PARTIAL | Reproduced image-import worker blocking on an ordinary Linux named pipe named .png; the test timed out after two seconds. Reject non-regular image paths before opening and verify descriptor type after open, matching the existing native-file policy. 31 renderer tests and strict Clippy pass. Racing path replacement still requires the pending nonblocking-open decision; ordinary file support and import limits unchanged. |
| B06-03 | PARTIAL | Current ShapeCanvas::add_image already commits active editors before insertion. Two new tests verify text and table sessions close, image stays selected, undo removes image independently from text/cell change and redo restores text/image; both pass and strict Clippy clean. Minimized decoded result retention verified separately in B06-01/B06 import work. Native dialog parenting/focus and non-Linux behavior remain unverified, so no production rewrite. |
| B14-06 | PARTIAL | Reproduced local navigation text keeping 1× raster after egui viewport switched to 2× DPI. Existing cache key and can_keep now include display density, preserving gesture reuse across ordinary camera zoom and pan. Actual test confirms larger texture on DPI change and no repeat uploads at unchanged DPI. 111 app tests, two ignored, strict Clippy pass. Gesture-time zoom sampling and native visual parity remain separately tracked. |
| B04-04 | FIXED (coverage) | Actual native egui pointer samples through ShapeCanvas::interact and paint generate the expected ordered Pen path and finite tessellated positions. Escape and focus loss remove live ink without scene mutation, release commits the exact samples and undo removes the stroke. New UI-event test passes, strict Clippy clean. Exact GPU versus CPU join appearance remains separate B07-01. |
| B07-03 | PARTIAL | Actual selected-line overlay output confirms lower texture, path and upper texture in scene stacking order. 20 drag frames and cancel retain both identities with zero texture uploads; deselection releases both handles and scene geometry is exactly restored on cancel. New test passes and strict Clippy clean. Per-frame geometry allocations and exact renderer parity still separate; do not introduce pooling without measurement. |
| B02-05 | PARTIAL | Reproduced rectangle draw followed by a move entirely in one egui event batch: the second drag was lost at one-shot return. Reuse Select dispatch for the remaining slice after completion, never replaying earlier drawing events. Test verifies exactly one moved rectangle and two independent undo steps; 114 app tests, 2 ignored, strict lint pass. Cursor ownership over floating panels remains a separate native interaction check. |
| B18-04 | PARTIAL | Reproduced hue mesh lacking intermediate corner rows, leaving diagonal chord between top and center, and normalized shortened-row gradient disagreeing with full-rect pointer coordinates. Add six samples within each existing corner, deduplicate rows and sample color at real x. Actual mesh verifies circular inset and color at y=3.5; 115 app tests, 2 ignored, strict Clippy pass. Opacity background remains approved square geometry; monitor appearance needs visual acceptance. |
| B13-02 | PARTIAL | Reproduced selected stable wrapped mixed English/Telugu paragraph bypassing Parley raster. Restrict temporary egui reflow to active resize only; settled selection/movement now use existing shared local content raster. Test verifies uploaded local pixels equal shared renderer exactly; 60-frame plain active resize test retains no local bitmap. 116 app tests, 2 ignored, strict lint pass. Active resize and native text-editor glyph metrics still differ; full live glyph parity needs a deliberate renderer strategy. |
| B05-05 | PARTIAL | Settled selected text now uses the shared text renderer (B13-02), including its actual system fallback. Native text editor still uses egui fallback, bitmap/color-only glyph portability unverified. No new fonts/dependencies added. |
| B14-02 | FIXED (reproduced editor path) | Actual 150% zoom followed by opening a text editor reproduced background density 0.375 instead of 1.5. Move settle repaint scheduling to paint independent of input; active text/table editors suppress low-density fallback while retaining full committed raster. Test verifies immediate 1.5 and settle at 300ms without navigation handler. 117 app tests, 2 ignored, strict Clippy pass. Ordinary gesture-preview density unchanged. |
| B12-02 | PARTIAL | Existing shared minimum table draft/commit extents verified under B08-04. New actual 50%-opacity 12pt table raster test verifies grid crossings have same alpha 128 as ordinary tracks, no double blend. Triangle GPU/CPU join parity remains open B07-01. |
| B31-04 (new) | FIXED | Reproduced a 12pt table local preview with only 2pt margin, clipping stroke. Local table raster now reserves actual style width plus antialias margin (half on each side), with existing backend limit. Full border fits and corner stays transparent; 32 renderer tests, strict Clippy pass. Text padding unchanged. |
| B15-04 | PARTIAL | Actual native Serif editor emitted Proportional family. Existing Parley renderer now exposes its resolved primary system face for source editing; desktop registers Serif/Monospace names using shared font bytes and face index, retaining fallback chains. Regression verifies exact shared bytes/index and Serif galley family; 118 app and 32 renderer tests pass, strict Clippy clean. Mixed-script fallback, live line metrics and dotted/rough stroke parity remain; no assets or dependencies added. |
| B02-05 follow-up | FIXED (reproduced pointer/cursor paths) | Reproduced horizontal resize cursor becoming default over occupied panel while actual resize continued. Shared engine exposes active transform ownership; selection cursor retains active gesture only while primary button is held, then panel hover resumes. Actual press/move/release test verifies cursor and changed width; 119 app +54 engine tests and strict Clippy pass. Earlier one-shot batch-event fix retained. Native panel hover acceptance remains. |
| B18-02 follow-up | PARTIAL | Actual pointer test opens Fill picker on None, clicks pattern and receives gray fill while stale draft remains. Explicit first fill pattern now dismisses only superseded Fill draft (not Stroke). 120 app tests, 2 ignored, strict Clippy pass. Previous HEX completion/rollback fix retained; opposite-channel preset dismissal policy unchanged. |
| B-02, B-03 follow-up | PARTIAL | Reproduced focused unselected Properties tile without border or labeled focus/activation event. Shared tile and custom swatches now emit labeled native button/selected state and focus outline; Fill/Stroke swatches distinct. Picker close and gradient controls also expose native button/slider semantics and visible focus; existing arrow behavior retained. Actual focus/Enter regression and 121 app tests (2 ignored), strict Clippy pass. Platform screen-reader and remaining non-toolbar custom controls require native review. |
| B11-01 follow-up | FIXED (text and table) | Native table editor receives actual text events with preexisting document redo. Disabled history panel click and direct history action leave the cell draft and redo available; Escape restores original cell, previous redo restores the removed shape. Focused regression passed. |
| B11-02 follow-up | FIXED (editor and transaction) | Reopened an actual cell widget after opening a new scene with reused table ID and different text; Ctrl+Z does not restore the previous drawing text. Verified prior source reset and transaction separation through real UI and engine tests. Focused regression and strict lint pass. |
| B12-03 follow-up | FIXED (reproduced cancellation/close paths) | Actual live text events reproduced Save As committing draft before chooser. Split chooser result (SaveDestination) from write (SaveTo); Save As and unnamed Save leave draft and undo intact until destination accepted, named Save still commits directly. Verified pre-chooser and confirmed snapshot, real disposable-file SaveTo roundtrip preserves original file, existing reopened alias Save tests pass. 124 app tests plus new confirmed-write test, strict Clippy clean. Native chooser visual acceptance still pending; a confirmed save failure retains the committed edit. |
| B03-05 | PARTIAL (coverage) | Existing line/arrow vertices are intentionally editable data. Actual test bends, straightens, undoes/redoes, reopens and bends the retained collinear vertex again, preserving exact points. 55 engine tests and strict Clippy pass. Automatic vertex removal would discard a deliberate editing handle and is not implemented without a product decision. |
| B21-03 | DEFERRED DESIGN | ISSUES.md:36 explicitly defers proportional corner scaling of text/equations while horizontal edges wrap, pending user confirmation. Current fixed-font reflow and exact undo/redo retained; no implementation or feature assumed. |
| B08-04 follow-up | FIXED (reproduced placement and cell history paths) | Straight/tap table placement, exact preview/commit extent, cell history and reused widget state verified in prior B08-04 and B11-02 tests. Audit of all current Scene::set_cell callers found only test/fixture construction; measured Engine::edit_table_cell is the actual desktop/CLI edit path. Documented raw setter contract, no invented auto-layout work. |
| B-02, B-03 further verification | PARTIAL | Export PNG button reproduced missing keyboard focus and native label event; same toolbar semantics now used for export buttons/close. Document menu has visible keyboard focus, Library insert/delete/add controls have meaningful native labels and focus borders (delete remains available while card/delete focused), LaTeX rows expose command labels and selected state without changing editor arrow navigation. Export focus/Enter regression and 126 app tests (2 ignored), strict Clippy pass. Native keyboard traversal/screen-reader acceptance pending. |
| B22-01 | NEEDS DECISION (reproduced) | Disposable current-branch probe confirms exact \\cb{0} parses, but \\cb{0}\\Rightarrow x returns None; temporary test removed and git diff clean. Existing custom rounded SVG boxes are not RaTeX parse nodes; parser global function registry is immutable and layout has no custom box hook. Preserve approved checkbox design. Requires approved native macro/layout extension rather than substituting different glyphs or splitting TeX strings. |
| B02-07 follow-up | FIXED (maintenance scope) | Remaining stale three-area/three-tool and placeholder title comments corrected. Existing Parley dependency used, strict lint clean, actual native-open fixture and focused desktop/engine regressions now exercise historical gaps (tracked separately by ID). No indiscriminate refactor. |
| B15-04 further verification | PARTIAL | Actual 4pt dotted line raster had alpha 255 in intended gap at (24,50), while live renderer uses round dots spaced 12pt. Existing tiny-skia zero-length round-cap dash test verified genuine dots; raster/SVG now both use 0-length dash and 3×width gap. Actual raster and resvg rendering of exported SVG verify centers and transparent gap; 34 renderer +4 exporter tests and strict Clippy pass. Solid joins/rough and mixed-script editor parity remain. |
| B07-01 | PARTIAL | Reproduced dashed arrow CPU losing solid live head ink, alpha 32 vs 48 at (95,46). Patterned shaft now materializes native dashed/dotted stroke outline and original-direction solid head, combines both into one filled path shared by raster/SVG. Actual tests compare head pixels against solid reference and rasterized SVG, max alpha 128 at 50% opacity. 35 renderer +4 exporter tests, strict lint pass. GPU overlapping stroke alpha and solid miter/triangle parity still open; no broad renderer redesign. |
| B11-03 follow-up | PARTIAL | Reproduced normal body press copying entire scene before real movement. A possible single/collective move now creates the undo snapshot only before first nonzero delta; active transform ownership no longer depends on that snapshot. Actual no-motion click/release preserves redo without copying, move/cancel/undo tests pass, including existing connector/group tests. Full eight-crate fmt, 269 passing tests (2 ignored), strict Clippy clean. Non-move transform/rejected shape snapshots remain separately identified. |
| B-01 follow-up | FIXED (full app frame regression) | Actual complete eframe test with selected object across forced 1×1, 16×16, 32×48, 80×80, 340×360, 928×150 and normal viewport reproduced f32 clamp panic in Properties/Group floating_bounds (55.909092 >55.90909). Derive maximum position from nonnegative remaining size rather than subtracting height from absolute bottom; preserve exact safe edge on reconstruction. Every full frame now tessellates finite geometry and leaves scene unchanged; 127 app tests (2 ignored) and strict Clippy pass. Native compositor visual acceptance remains distinct. |
| B15-05 follow-up | PARTIAL | Full app frame reproduces exact-fit panel rounding panic, now corrected at shared contextual geometry as B-01. Earlier non-overlap and tiny bounds, plus B18-02 stale fill picker fix, retain approved contextual controls. Actual native short-window layout acceptance pending. |
| B31-05 (new) | FIXED (reproduced export paths) | Actual export dialog attempted 1141×146 texture at valid backend max 1024, panicking; 1×1 surface also allocated unusable minimum-scale dialog. Bound preview width/height by actual backend and include effective width in cache key, round f64 preview density down before ceil conversion; hide impossible-size dialog while retaining snapshot and Escape. Tests verify 1024→2048→1024 preview limits, intact scene, no tiny allocation, resize and Escape. 129 app +4 export tests and strict Clippy pass. Final file export scale unchanged. |
| B29-01 | PARTIAL | Actual overlap/delete leaves frozen two-point arrow; attempted endpoint drag merely translated collapsed path. Restore ordinary endpoint hit radius for a collapsed pair and allow fully detached coincident pair to be picked at stored position, preserving documented freeze/no-deletion policy. New Escape probe also reproduced dropped two-offset payload on cancel; retain offsets for collapsed pairs. Actual recovery leaves one endpoint fixed, cancel restores exact frozen scene, undo/redo restores path. 57 engine +20 scene tests and strict Clippy pass. Unselected zero-length path remains geometrically invisible by policy; no new snap markers or automatic deletion. |
| B09-01 follow-up | PARTIAL | Under actual camera metrics reproduced (far 10-screen-point stroke at 500%, near 4-screen-point stroke at 50%, four-screen-point-wide rectangle sweep) = (hit,miss,miss). Eraser now uses shared topmost scene hit and 2 logical screen point interpolation, yielding (miss,hit,hit). Original bounded work, panel crossings, fade/undo and click policy retained. 129 app +58 engine tests and strict Clippy pass. Visible ring vs brush geometry and arbitrarily thin/long continuous sweep require explicit policy/geometry; no claim exact sweep. |
| B14-04 | PARTIAL | Eraser hit and sample spacing now use camera metrics (B09-01); previous constant screen handle work and table/stroke hit fixes retained. Presentation laser is a desktop-only overlay per ARCHITECTURE.md; screen-fixed-vs-world trail and ring-as-real-brush policy need user acceptance. |
| B19-03 | FIXED (reproduced idle Escape) | Actual Hand and Laser adapter frames both retained selected object after idle Escape. Idle Hand now dismisses selection without interrupting held pan; Laser first cancels active/fading ink, only later idle Escape dismisses selection. Preserved existing selection on tool switch, active gesture priority and modal gates. Headless real pointer/key regression verifies first/idle Escape, 130 app tests and strict Clippy pass. No new tool-switch policy assumed. |
| B19-04 | FIXED (reproduced thin marquee) | Actual 1pt-tall/wide deliberate long marquee rejected horizontal/vertical fully enclosed paths. Minimum 3 logical points now distinguishes clicks by longest drag axis rather than requiring both axes. Containment and group inclusion unchanged; test verifies both straight paths selected, intersecting rectangle excluded, tiny click and scene unchanged. 59 engine tests and strict Clippy pass. |
| B11-03 follow-up | PARTIAL | Source-confirmed whole-scene clone before rejecting incomplete drawing gestures in finish_shape. Validate segment through existing geometry and reject zero-area/nonfinite bounds before taking undo snapshot, preserving authoritative scene constructors. New regression verifies rectangle, straight triangle, short line and arrow taps leave scene/revision/redo unchanged; 60 engine tests and strict Clippy pass. Resizing/rotating/vertex/table press-time snapshots remain a separate cost. |
| B04-02, B29-01 follow-up | PARTIAL | Actual headless paint of a frozen coincident-endpoint arrow still generated nonfinite tessellated GPU vertices because the head bypassed the shared styled_path guard. Use that same solid path validation for the head. Regression combines collapsed and ordinary arrows, verifies finite vertices and retained ordinary ink; 131 app tests, 2 existing ignored, strict Clippy pass. Head/shaft overlap and invisible detached endpoint policy remain separate. |
| B03-04 | NEEDS DECISION (reproduced) | Disposable actual CPU render at x=100 nominal horizontal tip: width 2 has nonzero pixels x100..101 (alpha 224,96); width 4 reaches x104 (alpha 16); width 8 reaches x108 (alpha 64). Miter projection, not endpoint-coordinate drift; SVG shares the stroke path. Changing the sharp approved arrowhead or aligning its outer ink to the snapped endpoint changes appearance and stroke geometry. No unapproved visual change; probe removed. |
| B11-03 rotation follow-up | PARTIAL | Actual rotation handle press captured full-scene history despite no angular motion. Delay snapshot until first nonzero angle mutation; zero/returned bearing preserves exact original stored angle, including nonnormalized imported angles. Regression verifies no snapshot on press/equal sample, cancel and redo preservation, real rotation snapshot and exact undo/redo. 61 engine tests including connector coverage and strict Clippy pass. Remaining resize/vertex/table gesture snapshots still separate. |
| B11-03 resize follow-up | PARTIAL | Actual stationary 1×1 rectangle handle sample expanded it to 2×2, and press copied entire scene. Return exact original bounds at anchor; take snapshot before first area/text bounds or wrapping mutation. Test verifies stationary click/revision unchanged, real resize snapshot, exact return to anchor and no extra undo/redo entry. 62 engine tests including text and connector cases, strict Clippy pass. Vertex/table press-time snapshots remain. |
| B29-01, B11-03 vertex follow-up | PARTIAL | Actual recovered frozen arrow stayed expanded when dragged back to the press position (ordinary minimum-edge validation rejected original collapsed pair). Restore the exact pre-gesture scene and bindings on vertex return/cancel instead of reconstructing a path; first valid changed path now captures history, stationary and invalid samples do not. Existing fixture verifies frozen offsets, no snapshot for click, valid recovery, exact return, cancellation and undo/redo. All 62 engine tests and strict Clippy pass. Frozen visibility policy and table press-time history remain separate. |
| B11-03 | FIXED (historical press/rejected-draft cost) | Actual table divider press copied whole scene plus duplicate selected table. TableDrag now borrows original track data from the single history snapshot taken on finite changed pointer sample; cancel restores exact scene. With preceding fixes, no ordinary Select press (marquee/body/rotation/resize/vertex/table) or incomplete drawing tap allocates a whole-scene undo snapshot; genuine edits retain atomic history. New table test verifies no stationary snapshot or revision, exact cancel/undo/redo, existing desktop edit/overlay regressions retained. 63 engine tests and strict Clippy pass. First nonstationary table sample may still be clamped without changing a track; no claim of zero allocations for every rejected mutation or measured FPS. |
| B06-04, B07-03 layer follow-up | PARTIAL | Actual 400×300→1100×900 viewport invalidation replaced both existing nonempty layer handles Managed(1,2) with Managed(3,4). Refresh full pixel data using TextureHandle::set on the existing slots; drop genuinely empty layers. Reproduction verifies changed raster dimensions, uploads into original IDs and no handle frees; existing stacking/deselection and drag tests pass. 132 app tests, two ignored, strict Clippy clean after test-only lint correction. Backend may still reallocate physical storage on size change; no claim of zero uploads or measured FPS. Format limitations and remaining geometry parity separate. |
| B31-06 (new) | FIXED | Actual 3×2 PNG renamed .svg incorrectly routed to SVG parser before checking raster bytes, returning UTF-8 error. Existing byte signature now precedes any suffix fallback, valid SVG still uses bounded parser. Regression checks exact decoded pixels and logical sizes, existing suffixless/invalid SVG tests still pass. 36 renderer tests and strict Clippy pass. No change to supported format scope. |
| B-04 layout follow-up | PARTIAL | Actual hover at forced 16×600 opened clipped fixed-row menu. Require approved menu width, full viewport containment and no overlap with visible bottom controls. Actual hover/paint cases 16×600, 800×120 and 800×200 suppress infeasible popup; 800×400 normal hover remains. Existing keyboard, diagonal bridge and stable slot tests pass; 133 app tests, two ignored, strict Clippy clean. Touch-only native acceptance still unverified. |
| B19-01 | FIXED (historical drag-sample cost) | Latest actual 18-object mixed test: warmup 25.39ms/94,108 uploaded pixels, five moved frames 0.356/0.177/0.155/0.145/0.144ms with zero pixel uploads, exact undo. Original bug was full viewport render/upload on every movement; that no longer occurs. Debug CPU only, not display FPS. One-time release 177.88ms/2,304,000 pixels is tracked separately below rather than described as a fix. |
| B31-07 (new follow-up) | PARTIAL | Original B19-01 drag path eliminated repeated uploads; final native-quality mixed-scene raster still took 177.88ms in latest debug test (earlier 89.96ms), a single 2,304,000 pixel upload. Visual parity and release-build timing unverified; no renderer replacement or timing guarantee. |
| B14-05 | FIXED (historical cursor and no-op zoom) | Re-ran actual Space-over-handle cursor and clamped-zoom tests: both pass. Selection rotation/midpoint/endpoint circles and 8pt corner squares also verified as constant logical screen size at 25%, 100%, 500% zoom, consistent with the approved constant-size selection UI. Native compositor visual acceptance remains separate, not a reproduced remaining cursor/no-op defect. |
| B05-02 rotated editor follow-up | PARTIAL | Actual headless native editor on 90° saved text opened at its unrotated box origin, not visible rotated text origin. Keep source input upright but project the actual rotated top-left for widget and preview outline; retain unrotated measurement origin for commit. Test verifies visible anchor, longer edit preserving rotation/world origin and exact undo. 134 app tests, two ignored, strict Clippy pass. Exact native glyph/rotated-input parity remains separate. |
| B05-02, B21-01 editor follow-up | PARTIAL | Actual plain Price $5 opened a native outline 82.75×32 instead of measured 78.75×24; escaped and unmatched dollars used the same incorrect source-math branch. Share cached contains_rendered_equations across committed layout and native editor measurement, handle dispatch and outline, retaining literal source for real equations. Tests compare plain/escaped/unmatched bounds exactly; existing LaTeX source/commit tests pass. 135 app +36 renderer tests, strict Clippy clean. Native cross-font layout parity remains separate; earlier B21-01 renderer fix stays valid. |
| B21-01 | FIXED (historical math-fit guard) | Renderer regression for literal/escaped/unmatched dollars and existing fitted layout remains fixed; editor correction now shares exactly the same cached equation detection. Latest 36 renderer and 135 app tests passed. Remaining native text editor glyph metrics belong to B05-02, not this historical math-fit defect. |
| B18-05 | FIXED (historical shortcut and documented blank-click behavior) | Full eframe pointer regression reproduced closing picker but retaining selection. On primary press outside all occupied controls, actual picker and object/selection handles, complete valid pending HEX using the same commit path, clear picker and selection before painting, retain the original popup input gate for that press. Actual full-frame test verifies both panels close, no document mutation for untouched picker, typed HEX stays draft until blank click, one undo restores original color. File/history shortcut gating regressions preserved. 136 app tests pass, expanded full-frame case passes and strict Clippy clean. Native compositor visual layering remains unverified; no click-through feature added. |
| B18-01 | FIXED (white fill and documented live color feedback) | User-reported commit-only color square/hue/opacity preview now uses a transient selected appearance, outside saved Scene/history. Actual full app fill drag test verifies visible selected path fill before release, unchanged document, final color committed and exact one-step undo. Existing white/no-fill and pointer controls retained. Mixed math text test confirms changed red/blue-alpha preview pixels equal shared local renderer, only existing selected-content texture updates, neither surrounding texture uploads or frees. 139 app +36 renderer tests pass; strict Clippy clean. No FPS estimate or native GPU acceptance claimed. |
| B15-03 | FIXED (historical per-frame edits, shortcuts and opacity feedback) | Existing palette/file/history shortcut gates retained. Actual object-opacity rail test verifies initial press and held motion emit no property commit, transient opacity changes, release emits one final Style action. Shared transient preview paints simple objects directly and reuses selected local content pixels for text/table, without scene mutation or full-canvas uploads during color drag. Scope uses existing undo on release; no file-format change. 139 app +36 renderer tests, strict Clippy pass. Native display timing still unmeasured. |
| B31-08 (new) | FIXED | Actual selected 3000px image stayed at 2048px after max texture side rose to 4096. Key selected image by effective longest side, not merely whether cached pixels fit; refresh existing handle only when effective size changes. Test verifies 2048→4096→1024→4096, full resolution recovery, unchanged ID and no repeat upload at same limit; source asset preserved. All 139 app tests and targeted final regression pass; strict Clippy clean. |
| B-05 | FIXED (historical theme mismatch) | Actual theme-button pointer test performs light→dark→light; native egui Theme and widget Visuals.dark_mode match DrawCraft palette in each frame, and eframe clear_color exactly equals active canvas background. Startup explicitly sets light. Targeted test passes and strict Clippy clean; compositor screenshot acceptance remains separate. |
| B31-09 (new) | FIXED (reproduced derived-geometry cases) | Actual finite rectangle endpoints ±1e308 yielded infinite width yet constructor accepted it; actual finite serialized bend offset yielded a nonfinite world point yet Scene::validate accepted it. Share finite width/height/center predicate across construction, shape/text/segment/polyline bounds and native validation. Validate transformed segment points without allocating a second path. Regression rejects both before mutation/load, proves finite large 1e200 rectangle accepted without arbitrary extent cap. 22 scene +63 engine +11 storage tests, strict Clippy pass. |
| B08-01 | FIXED (historical rotated-cell bounds and dismissal) | Actual quarter-turn cell editor retained horizontal width and rejected correct visible hit extent. Compute inset in table-local axes and project all four rotated corners, giving the existing upright native editor its actual screen-space AABB. Tests verify 90° tall extent, interior click stays, unrelated horizontal click commits, actual cell padding stays inside the edit. 141 app tests and both final targeted tests pass, strict Clippy clean. Native source remains upright; no custom rotated text widget or screenshot parity claimed. |
| B12-04 | FIXED (historical validation/resource cases) | The historical 512MiB post-write cutoff was intentionally removed by approved CBOR design; no arbitrary file cap restored. Prior constructor checks enforce image dimensions and premultiplied data, uppercase hex accepted, local texture rounding bounded, derived nonfinite scene geometry rejected (B31-09). Existing owned hex string buffer now decodes in place (read two bytes, write one earlier byte), truncates and requests capacity shrink instead of explicitly allocating a second full image buffer. 512×512 exact-pixel and malformed-input tests; 23 scene +11 storage tests pass, strict Clippy clean. On-disk hex representation unchanged; no allocator peak-RAM claim or unapproved format migration. |
| B05-05, B05-02 fallback follow-up | PARTIAL | Actual native editor could not display Telugu glyph త despite Fedora having Noto Telugu faces already available to saved-text Parley. On open or source change only, query missing native characters, resolve actual cmap-bearing system faces through shared Parley resolver and register them at lowest fallback priority with shared bytes/stable face identity. Actual tests pass for existing text, newly typed Telugu and table-cell editor; scene round trip unchanged. 143 app +36 renderer tests, strict Clippy clean. Native shaping/complex-script metrics and non-outline glyph support still distinct limitations; no bundled font, new dependencies or custom text editor. |
| B-03 | FIXED (historical focus visibility and stable identity) | Actual Tab key events across two enabled toolbar controls and disabled Export visit both controls, move the visible approved focus border to the active rect, never focus disabled Export. Existing stable slot regression retains focus when Rectangle changes to Triangle; property, group, library, export and picker controls expose focus state and earlier actual keyboard activation tests remain. Targeted traversal test and strict Clippy pass. Platform screen-reader support is separate B-02. |
| B06-04 | FIXED (historical texture handle churn and decoder verification) | Earlier real viewport redraw, formatted text resize, and selected image limit changes now reuse texture handles; actual interaction regressions verify IDs/free/upload counts. New real generated TGA, PNM, HDR, Farbfeld and OpenEXR fixtures decode, plus a minimal 4×4 BC1/DXT1 DDS fixture. Existing PNG/JPEG/WebP/GIF/BMP/TIFF/ICO/QOI/SVG regressions pass. Document TGA suffix requirement, decoder-supported DDS variants and bounded RGBA8 HDR/EXR conversion without claiming all variants or expanding feature scope. 38 renderer tests pass, strict Clippy clean. Neutral handle palette issue tracked separately B02-06. |
| B18-02 | FIXED (HEX completion and target-scoped preset conflict) | Actual stroke preset click incorrectly discarded open fill picker. Restrict preset closure to picker.targets(fill); same-target preset supersedes its draft, unrelated target retains picker. Actual pointer regression verifies both behavior and correct blue preset values. Prior valid HEX completion/Escape, blank click commit and fill-pattern supersession tests remain passing. 145 app tests, two ignored, strict Clippy clean. |
| B10-02 | FIXED (historical jitter and lifecycle coverage) | Existing 1200×0.01pt jitter regression retains first meaningful point and fewer than 100 samples, with actual fade/panel break tests. Added actual canvas laser input through focus loss, tool switch and Escape; trail cleared each time, scene/revision/undo/redo untouched. Latest targeted tests and strict Clippy pass. Three-layer glow overlap is the existing presentation effect, not a separately reproduced correctness defect; no FPS or visual redesign claim. |
| B02-06 | FIXED (historical red-object handle and fractional raster mapping) | Rerun verifies actual red styled object gets neutral white/dark handle fills from separate theme ink, and fractional-DPI texel mapping retains exact physical scale. Both regressions pass. Public rendering color is documented theme fallback ink; arbitrary custom object stroke is ObjectStyle, not that parameter. The approved theme palette is unchanged. |
| B07-03 | FIXED (historical integration coverage and layer lifetime) | Latest actual rectangle/path/rectangle layer test retains stacking, zero uploads through 20 drag frames/cancel, exact undo restoration and correct handle release on deselection. Viewport redraw handle reuse tested separately in B06-04. Remaining per-path vector allocation was a source observation without measured defect; exact raster/vector stroke parity remains tracked independently in B07-01. |
| B14-06 | FIXED (historical display density invalidation) | Actual navigation content texture test rerun at 1×→2× display density: new correctly sized pixels on DPI change, unchanged texture and no uploads at steady density. Retaining vector-only navigation cache is intentional for responsiveness; local preview density is settled by existing render path. Native mixed-script layout parity remains B13-02, not a remaining missing-DPI-key defect. |
| B04-02 | FIXED (historical nonfinite GPU mesh, plus huge projection guard) | Earlier actual projected duplicate line/pen samples and collapsed connector heads now use shared validated path tessellation. Additional actual 1e200 finite world-coordinate image produced nonfinite f32 quad vertices; new projection boundary guards skip only unrepresentable quads/fills/hatches/handles and consecutive duplicate projected points, leaving normal objects visible and source geometry untouched. Headless actual mesh regression passes; 147 app tests and targeted final pass, strict Clippy clean. Extreme unrepresentable shapes are not claimed visually rendered; live/saved join/alpha parity remains separately tracked B07-01. |
| B13-02 | FIXED (historical settled/complex wrapped-text mismatch) | Actual active Telugu resize bypassed shared content raster even after settled selection became correct. Determine native preview compatibility once per resize using actual parsed equations, shaped non-ASCII clusters, RTL runs and native glyph availability; incompatible text retains shared local raster and same texture ID. Actual Telugu resize pixels match shared raster at two widths. Existing 60-frame ordinary mixed Greek paragraph with literal currency stays zero-local-bitmap during resize (125.62ms total debug reflow/paint, not GPU FPS). 148 app +38 renderer tests and strict Clippy pass. Compatible native fast preview may retain minor glyph metric differences; settled selection and complex text use exact shared raster. |
