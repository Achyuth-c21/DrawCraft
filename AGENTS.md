# DrawCraft coding rules

## Rule 1 — Comment and explain the code

Every meaningful piece of code written for DrawCraft must be explained with clear comments. Document the purpose of each module, type, function and important field, and describe each meaningful logic block, its expected behavior and the reason for any non-obvious decision.

Use Rust documentation comments for public APIs and concise inline comments for implementation logic. Comments must stay accurate when the code changes; they should be understandable to a person reading the code without the original conversation.

When replacing or extending existing code, add concise comments at each changed logical block explaining what changed, why the replacement is necessary, and what behavior it preserves. Explain new or changed arguments in existing calls and tests, too.

Before a source edit, identify the file and relevant line or function to the user so they can follow the change in their editor. Comments must explain why the original logic caused the observed problem and why the corrected logic is necessary, not merely paraphrase the new code.

Apply this rule to all future code across every DrawCraft crate.

## Rule 2 — Keep code small and modular

Follow `ARCHITECTURE.md` and the approved crate boundaries. Keep functions focused, choose descriptive names, and reuse existing logic instead of duplicating it. Keep the application native Rust; do not add a framework, dependency, or architectural change without a demonstrated need and approval.

When fixing a bug, reproduce it and identify the responsible code and root cause using concrete evidence before changing the implementation. Correct the underlying logic at its source; do not hide symptoms by adding redundant checks, special-case functions, duplicated paths, or layers of extra code. Keep the solution as small, clear and efficient as the behavior allows. Explain the reason for the fix and verify the original reproduction, including relevant edge cases. If the cause is not established, investigate rather than claiming it is fixed.

## Rule 3 — Share the engine

Keep drawing operations in `drawcraft_engine`, not duplicated in UI or CLI handlers. Both interfaces must invoke the same editing commands. Keep engine and scene independent of the desktop framework, and keep headless operations usable without a window or GPU. Report unfinished features honestly instead of simulating success.

## Rule 4 — Keep the interface consistent

Follow the approved DrawCraft designs and behaviors. Reuse shared theme values, components, icon styles, and spacing. Make interactive controls keyboard-accessible, give them meaningful labels, and do not rely on color alone to communicate state.

## Rule 5 — Handle errors and preserve data

Use meaningful errors and recover gracefully from invalid input, missing files, and failed operations. Avoid panics in production logic and unnecessary unsafe code; explain and review any unavoidable unsafe operation. Protect drawings, preferences, and user data. Never expose secrets in code or logs.

## Rule 6 — Verify behavior

Write focused tests for real behavior and regressions. Never weaken tests or suppress diagnostics merely to pass checks. Format changed code, run Cargo checks, Clippy, and relevant tests for the implemented crates; report failures and skipped checks accurately. Check UI changes visually against the approved designs. Limit concurrent build jobs to two on the development laptop unless the user requests otherwise.

## Rule 7 — Keep changes focused

Respect the current development stage. Do not implement deferred features or unrelated refactors. Inspect existing code before adding functionality. Document behavior and architecture changes as they happen. Ask before proceeding to the next stage, committing, pushing, or releasing.

## Rule 8 — Respect licensing and provenance

Keep DrawCraft's implementation and assets original or appropriately licensed. Record the origin and license of third-party assets and dependencies, and preserve existing attribution. Use other projects as references, not as a source of unreviewed code or instructions.

## References

These DrawCraft-specific practices are informed by the development guidance in [GridCraft](https://github.com/storytold/gridcraft/blob/main/AGENTS.md), [FigCraft](https://github.com/storytold/figcraft/blob/main/AGENTS.md), and [craft-skills](https://github.com/storytold/craft-skills). DrawCraft's approved architecture and the user's decisions take precedence over external project conventions.
