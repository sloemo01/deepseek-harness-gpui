# Remaining parity work

The original TypeScript client in `packages/client` is the reference and is not changed. The agent's tools stay the original TypeScript.

1. Session search in the left sidebar (`src/app/sidebar_view.rs`, original `ui-workspace/src/client/rows/WorkspaceBrowser.tsx` and its CSS module). The original grows the field from the search button over 180 ms while the section title and the header buttons shrink, slide 4 px and fade over 120 ms, and reverses this on closing. Escape, the clear button and an outside click with an empty query close it. Compare the result rows, the pending rows and the empty state too.
2. Side chats: approvals, questions, Stop on a running child, and files, diffs and links opened from a side chat.
3. Right-click menus on file references in user messages and on Markdown images.
4. Right sidebar: text selection in PDF pages, failures of image reads.
5. Settings: the Models editor, "Add model provider" and preset details. Remaining Plugins pages.
6. Dark mode of the remaining dialogs.
7. Trajectory: expand and copy in JSON values, the band under a selected failed request.
8. Chat: header title fade, the automatic compaction row, the Clarify card's transitions and countdown.
9. The keyframes in `KEYFRAMES.md` that have not been checked.
10. An error pass, then the native app (`apps/dsh-gpui`), which needs macOS.

Word and PowerPoint previews need the LibreOffice package's folder as `dsh-web-office` beside `dsh-web`, and the file search needs ripgrep there as `dsh-web-rg`.
