# Open issues

Reported on 2026-12-29 while testing `feat/18-color-picker`. All are deferred at the user’s request. The observed latencies are not measured benchmarks.

- [ ] **Slow first-time object selection and properties-panel opening** — Selecting a different object (reproduced with two lines and a circle) causes a perceptible delay before selection and its properties panel appear. Deselecting and reselecting the same object repeatedly is fast; switching to another object is slow again. The current interaction-layer cache is keyed to the selected object ID, so a switch requires fresh surrounding layers while a same-object reselect reuses them; profile this suspected bottleneck before changing the renderer. The earlier 118-test preview verified property edits and same-object deselection/reselection, not selection-to-panel latency when switching objects. Measure frame time and inspect first-selection layer rebuilding before making a targeted fix. User asked to defer; no further code changes made for this issue.

- [ ] **Live geometry preview lag** — User reports that a line may not appear during the drag and becomes visible only at the endpoint/release. They reproduced drawing-preview lag with triangle, rectangle, circle and arrow too. Expected: all five tools display their live geometry throughout the gesture. Investigate draft-render scheduling and time spent preparing the stationary canvas independently of the selection-panel issue; measure and reproduce before changing code. Deferred at user's request.

- [ ] **Hand-tool panning lag** — User reports extremely slow canvas movement when dragging with the Hand tool, visually estimated below 1 FPS; this is not a measured benchmark. Expected: continuous responsive panning without re-rasterizing the canvas for every pointer event. Compare the branch 14 viewport behavior, measure frame time and texture uploads, and inspect the panning/cache path before changing code. Deferred at user's request.

## Reopened after returning to the initial color-picker build

The later refinements were backed up and removed from branch 18 at the user's request, to isolate the initial post-design picker implementation. The following earlier issues are therefore open again; reproduce and verify them on the restored baseline before planning a change.

- [ ] **Picker appearance** — gradient square and multicolor hue rail had angular ends; round them to the approved FigCraft design. Center HEX text vertically and round the opacity strip/checkerboard edges.
- [ ] **Picker color and opacity live feedback** — the stroke/fill swatches and selected shape should update while dragging the color square, hue or picker opacity rail, not only when releasing. One gesture should create one undo step.
- [ ] **Object-wide properties opacity** — the main opacity rail should update the selected object in real time, independently of color opacity. Originally belongs to branch 15.
- [ ] **Outside-click deselection** — one click on blank canvas with the picker open should hide both panels and deselect the object.
- [ ] **Deselection latency** — tapping empty space visibly delayed selection chrome/panel disappearance; measure without discarding/rebuilding unchanged canvas content.
- [ ] **Discrete properties latency** — changing stroke, fill, width, style, corners, sloppiness or fill pattern visibly lagged; compare with live opacity. Originally belongs to branch 15.

The following three original performance reports were collected on the later branch 18 preview. They remain unverified on the restored checkpoint; re-test them before applying their proposed fixes.

## Branch 19 — Multi-selection

- [ ] **Multi-selection performance** — The user confirmed marquee selection and collective movement work in the rebuilt `feat/19-multi-selection` preview, but reported performance issues. Exact interaction and latency are not yet isolated. Reproduce and measure marquee drawing, selection completion and mixed-object dragging before identifying the root cause. Expected: responsive selection and collective movement without changing selection behavior. Deferred until feature implementation is complete.

## Branch 20 — Grouping

- [ ] **Select an individual object inside a group** — The user verified Group and Ungroup work, and a single click selects the complete persistent group. After selecting a group, they want a double-click/tap (or another approved gesture) on one member to select that object independently, without dissolving the group. Reproduce with a mixed group; preserve whole-group single-click selection and movement, and resolve conflicts with text/table double-click editing. Deferred at the user’s request; no code changes for this enhancement.

- [ ] **Grouping responsiveness** — Grouping and ungrouping are functionally verified, but the user reported sluggish interaction. Exact timings and specific bottlenecks are not yet measured. Reproduce selecting a persistent group, toggling Group/Ungroup, and dragging a mixed-object group; measure input-to-visible response and frame times, then isolate the responsible path. Deferred to the performance pass after feature implementation.

## Branch 21 — LaTeX and text sizing

- [ ] **Corner resizing enlarges the text box but not its content** — User verified inline/display LaTeX, including a multi-line `aligned` derivation. Dragging a corner of the selected standalone equation enlarges the selection rectangle horizontally, leaving the equation at its original size and producing empty space. Before dragging, the selection closely fits the equation. User also confirmed the same behavior for ordinary text boxes: all text boxes are affected, not just standalone math. Investigate the existing text-resize logic in `drawcraft_engine/src/resize.rs` (`text_bounds`) and `update_formatted_text_resize` in `drawcraft_engine/src/lib.rs`: normal text reflow intentionally changes width at fixed font size. Expected: corner handles proportionally scale the entire text or equation content; preserve wrapping via horizontal edge handles. Confirm the interaction design before implementation. Deferred at the user’s request; no code changes.

## Text properties — UI design mismatch

- [ ] **Font-style selection dropdown uses default widget styling** — During review of branch 22, the user reported that the font selection dropdown in the text properties panel renders with the generic Rust UI styling rather than the approved DrawCraft design. Compare the existing text properties design with the native dropdown and restore its approved appearance without changing font selection behavior. Record and verify the original affected feature branch before implementing. Deferred; no application code changes.

## Development workflow (decided 2026-12-29)

- Finish implementing the planned application features on their own numbered feature branches. Test whether each feature behaves correctly and fix functional blockers on that feature's branch before moving on.
- Record performance/responsiveness issues, such as slow dragging, drawing, selection, property changes or panning, in this file with the affected feature/branch and reproduction steps. Do not interrupt feature delivery to optimize them.
- Once the application features are complete, return to the performance backlog one issue at a time, with the corresponding original feature branch as the reference. Decide the actual fix branch from the complete application baseline so later features are not lost. Measure before and after, preserve explanatory comments, and confirm each fix with the user.
- Branch 19's earlier proposed responsiveness work was canceled and the empty branch deleted. No performance branch currently exists; the original picker-only branch 18 remains committed. The previous 19 numbering below is a historical proposal, not an active branch or permission to start.

## Future performance fix plan (deferred until feature implementation is complete)

Keep the approved color-picker work on branch 18. After feature implementation is complete, decide the follow-up branches by affected feature, using the latest complete application baseline. Use separate logical commits only after user verification; retest all related issues after each fix rather than duplicating work. Do not switch backward to older feature branches or redesign the UI. Document which original feature each fix affects. Before making changes, reproduce all three issues in the same native preview and measure CPU frame time, texture uploads and input-to-visible-response time on Fedora. Use the same empty, small mixed-object and larger drawing fixtures before and after. Target responsive interaction at the display refresh rate; for 60 Hz, aim for a frame budget of about 16.7 ms, not an unverified FPS promise.

1. **Live geometry preview lag — drawing tools (original branches 02/03)** — defer to post-implementation performance pass.
   - Reproduce each of line, arrow, triangle, rectangle and circle with press/move/release events. Verify the outline appears while the mouse is held.
   - Inspect `apps/drawcraft_app/src/shape_canvas.rs` (`interact`, `paint`) and `interaction_overlay.rs`. Separate the time spent preparing stationary content from the draft geometry and request repaint on movement.
   - Reuse the existing live vector renderer for simple drafts; avoid full-canvas rasterization on the first/each draft frame. Keep expensive existing text/table/image content cached only as needed.
   - Verify all five drafts track the pointer, no persistent objects are created until release, Escape cancels, and final positions/styles match the preview. Measure first-motion and held-drag frame times.

2. **Hand-tool panning lag — viewport (original branch 14)** — defer to post-implementation performance pass.
   - Reproduce Hand drag and compare two-finger pan at the same zoom, object count and viewport. Record slow frames and texture uploads when moving inside and beyond the cached region.
   - Inspect `shape_canvas.rs` (`interact_navigation`, `paint`), `canvas_view.rs` (camera and raster region) and `interaction_overlay.rs` (navigation renderer). Check whether each pointer sample rebuilds raster regions, stationary layers or local textures.
   - Keep simple objects as live vectors during camera movement and reuse bounded expensive object textures; move the viewport transform rather than rerasterizing unchanged content. Preserve its grid phase and current zoom.
   - Verify mouse and trackpad pan, crisp vector lines, fixed screen grid spacing, unchanged document geometry, and no repeated full-canvas texture uploads during ordinary dragging. Compare measured frame times.

3. **Slow first-time object selection and properties-panel opening — properties and selection (original branches 15/16)** — defer to post-implementation performance pass.
   - Reproduce line A → empty canvas → line A (warm selection), then line B and circle (object switch). Measure selection-to-visible-panel latency and surrounding layer rebuilds.
   - Inspect `interaction_overlay.rs` (`LayerKey`, `paint`, `cached_object`), `shape_canvas.rs` (selection rendering) and `main.rs` (selection and panel routing).
   - Test direct vector rendering of simple shapes/lines rather than rebuilding a raster cache around every newly selected object. Keep per-object cached content for images, text and tables where beneficial. Confirm correct stacking and appearance; do not cache a full canvas for every possible selected ID.
   - Verify first and repeat selection of different objects respond similarly, click away dismisses both panels, resize handles stay screen-sized, and every property/opacity control remains live and undoable. Check that edits still render and save correctly.

Run focused regressions after each change; format, test, strict Clippy and build the native executable with at most two build jobs. Review measured results and the actual preview with the user before marking the corresponding issue complete or committing. Keep explanatory comments at each changed logical block and identify file/line locations to the user before editing. Do not start performance changes during the current feature-implementation phase. The earlier completed refinements are backed up; recover the appropriate focused changes after reproducing the issues, rather than blindly redoing them. The picker-only baseline passed 113 tests, strict lint and the debug build.

## Branch 26 — CBOR storage review (deferred)

Reproduced against the adapted CBOR implementation at commit `00839f1` using disposable test files. The user requested documentation only; no fixes were applied.

- [ ] **High — concurrent Library updates can overwrite other windows' additions.** Two windows read the same catalog; A adds an item and saves, then B adds an item and saves its stale catalog. A's addition disappears. Expected: reload and apply each requested update under a cross-process lock, with atomic replacement and stale selection protection. See `apps/drawcraft_app/src/library_panel.rs` and `crates/drawcraft_storage/src/library.rs`. Deferred.
- [ ] **Medium — non-regular files can block the native opener.** A disposable named pipe ending in `.drawcraft` made the loader wait until a two-second timeout. `read_native` opens the path before checking its file type. Expected: reject non-regular paths without blocking, while ordinary invalid text files continue to fail format validation. Deferred.
- [ ] **Permission preservation — explicitly deferred/out of scope for now.** A private drawing with Unix mode 0600 became 0644 after an atomic save under umask 022. The user declined this hardening change. Retain the finding for later review only.

## Branch 28 — CLI review (verified fixes)

- [x] **High — concurrent CLI edits could overwrite one another.** Reproduced with a batch blocked on stdin and a second successful edit; the second writer's object disappeared. Now edit, apply and forced recreation use the same canonical-path OS lock across load/edit/save. A competing CLI fails promptly without changing the file; a subsequent retry preserves both objects. Actual two-process reproduction passed, including alias paths and automatic lock release after a killed writer. Concurrent desktop/CLI editing remains a separate deferred issue.
- [x] **Medium — editing through a symbolic link replaced the link itself.** Existing-drawing edits now resolve the regular .drawcraft target before locking and saving; verified the original was updated and the symbolic link remained intact.
- [x] **Medium — a disconnected output consumer caused a panic after a successful save.** File operations now report success once the atomic write completes, and stdout acknowledgements are fallible; a disconnected inspect consumer also exits without panic. Verified the edited drawing contains exactly one new object.
- [x] **Medium — exclusive creation and export could overwrite existing directory entries.** New and export reject symbolic-link destinations, including dangling links. The no-clobber writer publishes the complete sibling temporary file atomically, refusing any already-existing destination at publication. On a filesystem without hard links it returns an explicit error rather than risking replacement. Tested existing-file preservation and link rejection. No new dependencies.

All 145 workspace tests, strict lint and the desktop/CLI development build passed on Fedora. These fixes are CLI-scoped; ordinary desktop replacement and Library behavior are unchanged.

## Branch 30 — measured responsiveness pass (2026-12-31)

The discarded Settings draft is backed up separately. The active performance branch is based on the integrated branch 29 checkpoint plus the checkbox work. No new settings features are included.

First measured fix: in `shape_canvas.rs`, simple geometry scenes now reuse the existing navigation vector painter during drawing, selection and pan/zoom instead of rebuilding whole viewport textures. Draft previews continue to use the same geometry. Mixed content retains its existing raster and local-content routes; the pan gesture now uses the existing live navigation interval. This is a targeted rendering change, not a new cache.

Headless debug-build test on Fedora, 1280×800 viewport, 30 rectangles, same fixture, including egui tessellation but excluding native input delivery, GPU submission, and compositor/display latency. Command: `cargo test -p drawcraft_app --offline -j2 measure_interaction_frames -- --ignored --nocapture`.

| Scenario | Before mean CPU frame | After mean CPU frame | Before uploaded pixels | After uploaded pixels |
|---|---:|---:|---:|---:|
| 36 selection/deselection frames | 108.02 ms | 0.23 ms | 122,112,000 | 0 |
| 8 first draft frames | 67.51 ms | 0.21 ms | 18,432,000 | 0 |
| 12 pan frames crossing cache bounds | 64.49 ms | 0.07 ms | 27,648,000 | 0 |

Do not equate these CPU times to displayed FPS. Pending: visual acceptance of existing styles, hover and selection; reproduce mixed text/table/image scene interactions and property edits, multi-selection and group/ungroup with actual user drawings. No existing issues are closed solely on the synthetic result.

### Eraser preview (user report, same branch)

- User reports that erasing is not smooth. On the same 1280×800 headless debug viewport with 30 rectangles, ten newly marked objects in a sweep previously triggered whole-canvas uploads after each new mark (mean paint 71.12 ms, 23,040,000 uploaded pixels). Root cause: marked eraser targets forced simple geometry out of the vector-only path into the full raster preview.
- Fix: keep vector-only scenes in the existing vector painter and resolve the same 30% fade into a temporary object style, without mutating the document. Mixed image/text/table erasing still follows the existing raster path.
- Same fixture after: mean paint 0.46 ms; zero uploaded pixels. Bench also verified ten objects remain in the document until release, only those ten are removed, and a single undo restores the original scene. CPU paint/tessellation only; not on-screen FPS or input hit-test time. Run `cargo test -p drawcraft_app --offline -j2 measure_eraser_frames -- --ignored --nocapture`. Pending manual and mixed-content verification.

## Library placement — user feedback (2027-01-01)

- [x] **Drag and drop from Library onto the canvas.** Allow an item to be dragged out of the Library and dropped at the chosen canvas position, preserving its geometry and existing group structure. Keep click-to-insert available.
- [x] **Avoid overlapping click-to-insert placements.** Reconfirmed by the user in the installed 1.0.0 desktop on 2027-01-01 (master `8624252`): open the Library and click the same item several times without moving the inserted objects. Every new editable instance stacks at the same canvas position, so the user cannot tell how many copies have been added. Clicking different items reproduces the earlier report as well. Source inspection: `apps/drawcraft_app/src/shape_canvas.rs::insert_library` always passes the unprojected visible canvas center to `engine.insert_fragment`. Expected: keep the first insertion near the canvas center, then place each successive insertion slightly farther away at a nearby free spot, with a small visible gap between item bounds so each copy is individually visible and countable. Preserve the inserted item's geometry, group structure, existing objects, selection and undo/redo behavior. Verify repeated same-item and mixed-item clicks, at different zoom levels, without introducing a large displacement. Implemented with ink-aware spacing and a visible placement fallback.

- [x] **Automatically focus Library search when opening the panel.** User report on installed DrawCraft 1.0.0 (2027-01-01): opening the Library and typing immediately does not send text to its search field unless the user clicks the field first. Expected: place the keyboard caret in the Library search field as soon as the panel opens; ordinary typing should filter entries immediately without an extra click. Preserve focus for normal search use, including click-to-insert while the Library remains open; do not steal focus from deliberate canvas/text editing or modal dialogs. Verify opening/reopening, typing immediately, successive insertions and closing the panel. Investigate the existing search TextEdit in `apps/drawcraft_app/src/library_panel.rs` and the Library toggle in `apps/drawcraft_app/src/main.rs`. Implemented single-focus request on open and after saving.

Implemented in branch 32, with regression tests for drag/drop, trash drag cancellation, search focus, thick strokes and oversized placement.

## Freeform vector paths — CLI drawing feedback (2027-01-01)

- [ ] **Support editable closed, fillable Bézier/freeform paths.** The desktop and CLI currently provide basic rectangle, triangle and ellipse primitives plus open line/arrow and freehand strokes. They do not expose a general closed curved path with independently editable control points and a solid/patterned interior fill. During an AI-agent illustration test, this made natural silhouettes and curved features (such as a walking cat's body, ears, limbs and facial contours) require many overlapping primitives or pen strokes rather than a small number of coherent editable vector shapes.
  - Desired behavior: represent a custom path with line and Bézier segments, a closed/open state, stroke and fill; allow the CLI to create/edit these paths directly using coordinates/control points. Keep closed curves editable in the desktop and consistent with selection, movement, resizing, rotation, grouping, undo/redo, CBOR save/open, and PNG/SVG export.
  - Define the exact path syntax, curve types, control-point UI and compatibility strategy before implementing. Reuse shared engine/scene/render logic and validate malformed or degenerate paths. Do not rasterize artwork or add dependencies merely to work around missing native path support.

The user requested documentation only. Defer design, implementation and validation to a later development stage; no changes to the 1.0.0 feature scope.


## Group selection outline — user report (2027-01-01)

- [x] **Persistent groups showed individual member boxes.** Selecting a grouped illustration with 4,527 native objects drew internal rectangles over its details. The selection painter reused temporary multi-selection chrome after grouping. The engine now combines member bounds per persistent group (and indexes selected IDs once); the painter emits only its shared box and rotation dot for a single persistent group. Temporary multi-selection and mixed group/loose-object selection retain separate visible units. Group/ungroup and mixed-selection regressions passed along with 323 workspace tests and strict scoped Clippy. No drawing-format changes.


## Large grouped marquee — user report (2027-01-01)

- [x] **Selecting a large existing group could freeze the desktop.** A disposable copy of the 4,527-object ginger-cat drawing reproduced the report: ordinary ungrouped marquee completed in about 3 ms, but reselecting the grouped drawing did not finish within an eight-second diagnostic timeout. Root cause: for each selected ID, the engine traversed its entire persistent group and linearly searched the enclosed ID vector for every peer (cubic work for one fully enclosed group). Now index enclosed IDs once and evaluate each group once, preserving the all-or-none rule. The same grouped marquee completed in 4.37 ms of debug CPU time; the 4,096-object full/partial marquee regression passed. The grouped outline fix remains intact. This measures CPU logic only, not native display FPS; ungrouped 4,527-object painting/tessellation still takes about 37–38 ms in the debug fixture and is not claimed to be a GPU FPS measurement.
