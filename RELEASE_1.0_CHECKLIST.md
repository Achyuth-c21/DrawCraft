# DrawCraft 1.0 release readiness

Scope: finish and stabilize existing functionality. No new features, no redesigns, no implementation authorized by this checklist. Linux first. Source: existing ISSUES.md and branch 29 FUTURE_CHECKLIST.md, reviewed 2026-12-31. Open items require re-verification on the selected integrated baseline; they are not all proven to still reproduce.

## 1. Establish the release baseline
- [ ] Review branches 01–29 and select a single integrated, tested release baseline; preserve branch 22's uncommitted work. Branch 27 is an experimental storage rewrite, not the chosen format.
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
- [ ] Run workspace tests, formatting and strict Clippy; build with at most two concurrent jobs on the laptop. Check for crashes, panics, unnecessary copies/allocations, and maintainability against AGENTS.md.
- [ ] Verify Linux installer, native file association, launch, upgrade/uninstall and retention of user drawings; keep Windows/macOS deferred unless scope changes.
- [ ] Review README, user instructions, attribution/license, package metadata and version numbers; update only once release scope is approved.
- [ ] Resolve critical release blockers, document outstanding limitations honestly, and obtain user approval before commit/merge/push/release.

Existing feature ideas remain in FEATURES.md; detailed reproductions remain in ISSUES.md and storage checks in FUTURE_CHECKLIST.md. No feature work or source edits performed in preparing this note.
