# DrawCraft future checklist

Use simple checkboxes to record work only after it has been implemented and verified.
The selected native document implementation is **Adapted CBOR** on branch 26.
The separate rewrite was a comparison experiment, not the selected implementation.

## Verified native document baseline

- [x] Save and open native uncompressed CBOR files directly; no intermediate JSON.
- [x] Validate file signature, document version, and editable scene data before opening.
- [x] Preserve atomic replacement and the original drawing on handled write failures.
- [x] Reject all tested truncated and malformed binary documents without a crash.
- [x] Preserve prior drawings when a disposable save process is forcibly interrupted.
- [x] Complete 250 consecutive verified save-and-open cycles.
- [x] Remove the arbitrary total document-file size cap.
- [x] Save and reopen a real 603,980,855-byte synthetic drawing with all 11 objects preserved exactly (headless storage benchmark, not GUI startup).
- [x] Verify that PNG/SVG embedded scene metadata contains the native binary payload.
- [x] Convert and verify a separate copy of all eight Library items; the original installed application's Library remains untouched.
- [x] Build the adapted desktop application and pass 138 relevant tests and strict lint.

## Document integrity

- [ ] Design a versioned, streaming integrity check (checksum) to detect accidental binary corruption.
- [ ] Reject corrupted payloads that still look structurally valid before replacing the open scene.
- [ ] Test bit flips, truncated headers and payloads, incorrect checksums, and unsupported versions.
- [ ] Explain clearly that checksums detect accidental corruption, not deliberate tampering or encryption.

## Crash-safe saving and recovery

- [ ] Review and test durable atomic replacement, including whether parent-directory synchronization is required on each supported OS.
- [ ] Test actual sudden power-loss recovery separately from process-kill simulations.
- [ ] Identify abandoned application-owned temporary files without deleting a live save or a recoverable drawing.
- [ ] Define and verify conservative recovery/cleanup behavior for abandoned saves.
- [ ] Verify failed saves preserve the previous file, including disk space, permissions, write and rename failures.
- [ ] Verify concurrent access and external file modification do not silently lose unsaved work.

## Untrusted input and resource exhaustion

- [ ] Extend deterministic malformed-file and mutation tests; detect hangs, crashes, and excessive allocation.
- [ ] Validate declared container/string lengths and nesting against actual input and available resources.
- [ ] Preserve streaming file I/O without a hard-coded total document-file size limit.
- [ ] Verify graceful, actionable errors under disk-full and memory-constrained scenarios.
- [ ] Benchmark large genuine drawings with images, equations, tables, groups and many objects in the full desktop app.
- [ ] Repeat performance and memory measurements after integrity and durability changes.

## Architecture and portability

- [ ] Review codec and file I/O separation for maintainability; avoid wholesale rewrites or whole-document buffering without demonstrated benefits.
- [ ] Verify Windows and macOS native file associations, installation, atomic replacement, and large-file round trips on those operating systems.
- [ ] Verify one native document opens and saves without data loss across Linux, Windows and macOS.
- [ ] Re-run shared regressions and failure tests before choosing or releasing future format changes.

## Deferred code-review findings

- [ ] Prevent stale concurrent Library updates from losing another window's additions or deletions; use a shared transaction/lock and reload the latest catalog before applying only the requested change.
- [ ] Reject non-regular paths (including named pipes) without blocking the native file loader.
- [x] Prevent concurrent CLI edits of the same drawing from silently overwriting one another; verified the blocked-stdin batch conflict and post-exit retry.
- [x] Preserve symbolic links during CLI edits, reject existing link destinations on new/export, and handle disconnected output after successful commits without panic.
- [ ] Preserve existing file access permissions across atomic saves (explicitly deferred by the user; do not implement without a later decision).

See ISSUES.md for reproductions and separately recorded UI issues; FEATURES.md for feature planning.
