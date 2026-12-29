# Future feature ideas

Record new feature ideas here when the user proposes them. An entry is a backlog idea, not approval to implement it. Keep bugs and responsiveness reports in `ISSUES.md` and architectural decisions in `ARCHITECTURE.md`.

## Ideas

- [ ] **Dynamic canvas scrollbars based on drawing extent** — Show horizontal and vertical scrollbars when the drawn content extends beyond the visible canvas, so users can see their position in a long or wide drawing and navigate between distant objects. Derive the scroll range from the outermost drawn objects (including the current viewport when panning) and let it expand as the user draws farther away. The canvas remains infinite; scrollbars indicate the extent of existing content, not a hard drawing boundary. Design and implementation deferred.

- [ ] **Direct font-size entry in text properties** — Make the numeric value between the existing minus and plus buttons editable, so users can type the desired font size directly instead of repeatedly clicking either button. Preserve the existing increment/decrement controls and validate entered values using the supported font-size range. Design and implementation deferred.
