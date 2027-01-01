# DrawCraft 1.0 release readiness

Scope: finish and stabilize existing functionality. No new features, no redesigns, no implementation authorized by this checklist. Linux first. Source: existing ISSUES.md and branch 29 FUTURE_CHECKLIST.md, reviewed 2026-12-31. Open items require re-verification on the selected integrated baseline; they are not all proven to still reproduce.

## 1. Establish the release baseline
- [x] Review branches 01–30 and select an integrated stability baseline. Branch 27 is an experimental storage rewrite, not the chosen format. Branch 31 preserves the existing responsiveness baseline.
- [ ] Verify which features and fixes are present in that baseline; do not assume all branches are merged. Keep deferred collaboration and feature ideas outside release scope.

## 2. Existing functional and UI issues
- [ ] Live geometry while dragging rectangles, circles, triangles, lines and arrows.
- [ ] Color picker: approved styling, live stroke/fill and opacity feedback, one undo step per gesture, and outside-click deselection.
- [ ] Text/LaTeX: reproduce text-box corner resizing versus content scaling; verify font-style dropdown matches the existing design. Check current autocomplete behavior against the agreed scope without expanding it.
- [ ] Grouping: verify select/move/resize/ungroup and undo; clarify the previously deferred individual-member selection behavior before deciding release scope.
- [ ] Verify consistent keyboard shortcuts, focus, clipboard, selection handles, panel layout and accessibility across existing tools.

## 3. Responsiveness (known reports, measurement pending)
- [ ] Measure and fix first selection/property-panel opening and deselection latency.
- [ ] Measure and fix drawing-preview lag and Hand-tool/trackpad pan and zoom lag.
- [ ] Measure and fix property edits, marquee selection, mixed-object drag, and group/ungroup latency.
- [ ] Benchmark large mixed drawings on the target Fedora laptop (frame time, memory, and CPU); profile first and compare before/after on the same fixtures. Avoid speculative caches or rewrites.

## 4. Data reliability
- [ ] Retest native CBOR save/open, validation, atomic saves, interrupted and failed writes, and large files in the desktop UI. Distinguish prior verified headless tests from desktop verification.
- [ ] Check unsaved-work protection, concurrent/external changes, and crash recovery; scope any missing behavior before implementation.
- [ ] Review corruption detection and malformed-file/resource exhaustion coverage from FUTURE_CHECKLIST.md; verify named pipes cannot block the opener.
- [ ] Fix the known concurrent Library stale-update/lost-item issue; verify two windows can add/remove independently.
- [ ] Recheck prior CLI concurrency, symlink and failed-output fixes on the integrated baseline.
- [ ] Verify undo/redo across drawing tools, properties, grouping, tables, connectors and save/open; check PNG/SVG export fidelity and editable document round trips.

## 5. Release gate
- [ ] Walk through all existing tools with a fresh installation and a realistic drawing: create, edit, save, close, reopen, export; include negative cases and repeated operations.
- [x] Run workspace tests, formatting and strict Clippy with at most two concurrent jobs on the laptop. At the January 1 checkpoint, 310 tests passed and two existing tests were ignored; optimized app suite: 154 passed, two ignored. Repeat at the final release revision.
- [ ] Verify Linux installer, native file association, launch, upgrade/uninstall and retention of user drawings; keep Windows/macOS deferred unless scope changes.
- [ ] Review README, user instructions, attribution/license, package metadata and version numbers; update only once release scope is approved.
- [ ] Resolve critical release blockers, document outstanding limitations honestly, and obtain user approval before commit/merge/push/release.

Existing feature ideas remain in FEATURES.md; detailed reproductions remain in ISSUES.md and storage checks in FUTURE_CHECKLIST.md. No feature work or source edits performed in preparing this note.


## January 1 stability checkpoint

Baseline: `fix/31-release-stability`, 120 local commits through `f1c78e2` before this documentation update. The original responsiveness branch and master remain unchanged. `CODE_REVIEW.md` is authoritative for the individual findings.

- 82 historical findings fixed, 17 partial, two awaiting decisions, two intentional and two deferred. 19 still need work or acceptance. The abandoned storage experiment is not applicable.
- Six optimized mixed-scene benchmark runs: 30 movement samples at 0.0079–0.0347 ms CPU with zero uploaded pixels while moving; one final redraw at 5.322–12.589 ms CPU. The mixed eraser's subsequent marks took 0.0049–0.237 ms CPU. These are headless CPU measurements, not GPU FPS. Native compositor timing and larger mixed drawings still require verification.
- Remaining rendering and editor acceptance: B05-02/B05-05 (native editing versus saved glyph metrics), B07-01/B12-02 (stroke joins and overlap), B03-04 (approved sharp arrow appearance). Preserve the current design until actual differences are reviewed.
- Native desktop acceptance: B06-03 (file picker stacking/focus), B14-01 (Wayland pointer disconnect/rebind), B-02 (accessible tree passes; platform adapter not enabled), B-09/B18-03 (minimum width, palette and narrow picker tradeoffs).
- Remaining behavior decisions: B09-01/B14-04 (visible eraser brush and laser behavior), B22-01 (native checkbox math integration), B29-01 (collapsed free arrow). Do not delete user-authored vertices or objects without a defined behavior.
- Remaining filesystem edge cases: B12-01/B23-02/B28-01/B28-02 (ordinary named pipes rejected; rare file-replacement race), B24-02 (atomic export symlink replacement race). Do not add a low-level dependency without approval.
- Still required before calling this 1.0: native create/edit/save/close/reopen/export, a real interaction and modal test, installer/upgrade checks, licensing/version and release authorization. No push, merge, install or publication is part of this checkpoint.
- Follow-up: on the later clean stability build, full workspace checks passed 311 tests and the optimized app suite passed 155, two ignored. Isolated native Wayland startup/frame submission and display shutdown tested. Actual native X11 rectangle creation, Save, Undo/Redo with Save, normal close/reopen, and release CLI PNG/SVG export passed on a synthetic editable drawing. This addresses the representative edit/save/reopen smoke route; real GNOME portal, physical trackpad, remaining tools and installer acceptance still stand.
- Native X11 text and image-chooser follow-up: editing a first text, canceling New without losing its draft, canceling a second text edit, independent Undo/Redo and Save passed. Actual private GTK portal requests carried the correct parent XID to frontend/backend; transient parent confirmed, Cancel preserved responsiveness, and a second real chooser imported a synthetic PNG and saved it. The GNOME Wayland portal and physical trackpad remain unverified.

### Later stability checkpoint
- 129 local commits through `286f0dd` before this documentation update. 86 historical findings fixed, 13 partial, two awaiting decisions, two intentional and two deferred: 15 applicable findings still need work or a decision.
- Native Mutter test initialized the actual Wayland pinch hook, measured 0.33% whole-app idle CPU over a 3-second sample, and exited on deliberate private display shutdown. Physical trackpad rebind is still an acceptance test.
- Right-edge/35%-zoom text layout and host glyph coverage verified; tabs now follow the native four-space policy exactly in raster and exported SVG while retaining source bytes.
- Actual mixed-scene translucent-arrow screenshot regression: committed and selected minimum red 127, zero dark-overlap pixels, 3421 blue pixels each outside selection handles. Fractional translation and opacity changes reuse a bounded shared coverage mask. Opaque joins and the 3-pixel triangle apex difference remain.
- The remaining choice groups are: native screen-reader dependency feature; narrow layout/contrast; opaque arrow/triangle stroke joins; eraser/laser semantics; rare file replacement and symlink races; native checkbox parser integration; collapsed-arrow visibility. Do not call these fixed, add dependencies, change approved behavior, rewrite the renderer, or publish a release merely to reduce the count.


## 1.0.0 release scope — January 1

- The user approved leaving the 15 outstanding historical findings unchanged for this release. These are accepted/deferred, not falsely marked fixed. Prior evidence and limitations remain in CODE_REVIEW.md; the abandoned CBOR rewrite, Settings experiment, collaboration and TinyASR integration are outside this release.
- User-tested late changes: Group/Ungroup, Add to Library, Delete, Bring Forward and Send Backward in the context menu; selection clearance scales with zoom with a minimum gap; each selected member has a visible outline; collective rotation preserves group membership and supports one-step undo/redo.
- A local Fedora RPM replacement of the earlier stability preview was verified byte-for-byte for the desktop and CLI, with user authentication. The later selection/rotation preview passed 320 workspace tests (two existing ignored), strict scoped Clippy and a release build; repeat checks at the versioned release baseline.
- Library drag-and-drop and non-overlapping click insertion are logged in ISSUES.md, not implemented. The user chose to leave the last reported nested-object click-selection concern alone.
- Release target: 1.0.0, Linux only, existing PolyForm Noncommercial license unchanged. Historical branches remain available; their newer integrated implementations take precedence. Publishing and pushing require the user's explicit authorization.
