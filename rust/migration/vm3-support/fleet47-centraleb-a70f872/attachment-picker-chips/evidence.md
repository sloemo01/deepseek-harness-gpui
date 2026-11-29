# fleet47 `attachment-picker-chips` evidence

## Scope and exact revisions

- Lane: `attachment-picker-chips`
- Candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273`
- TypeScript/React oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged from fleet45)
- Rust clone used read-only exact-revision inspection: `/Users/devin/repos/deepseek-harness-gpui`
- Oracle clone: `/Users/devin/repos/deepseek-harness`
- Validation surface: picked files, attachment chips, preview/removal, upload admission, exact UI states.

No product source was edited. No commit, push, PR, branch switch, cargo build, dependency install, broad test suite, or extra worktree was performed.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json` was present and exact:

- `candidate_commit`: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- `built_at`: `2026-11-29T06:54:46.166035+00:00`
- `dsh-gpui` sha256: `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`
- `dsh-gpui` size: `59187744`
- `dsh` sha256: `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`

Both files were rehashed in this lane and matched (`binary-verification.json`).

First serialized probe timeline (`runtime-summary.json`, `logs/runtime-actions.jsonl`):

- lock initially held by `composer-submit-draft-paste`, then acquired atomically by this lane at `2026-11-29T07:03:04.777701Z`
- binary launched at `2026-11-29T07:03:04.782646Z`, pid `37862`
- backend ready at `2026-11-29T07:03:05.041475Z`
- screenshots captured `2026-11-29T07:03:06Z` through `2026-11-29T07:03:26Z`
- process tree killed, `/tmp/dsh47-attachment-picker-runtime` removed, lock released at `2026-11-29T07:03:27.368360Z`
- no panic in stderr; isolated runtime state removed

A second probe was started with slower/explicit focusing of the macOS Go-to-Folder sheet. Its status is recorded in the final `result.json`; if it did not acquire the shared lock before reporting, the first probe remains the completed runtime evidence.

## Runtime observations

The first exact-binary probe created an ordinary session view (`screenshots/01-session-after-bootstrap.png`). Typing `/file` and pressing Enter invoked the macOS native picker: subsequent captures are the picker window rather than the main composer (`screenshots/03-after-text-picked.png` through `06-after-image-picked.png`). This is direct runtime confirmation that the synthetic leading File row is present/actionable in an ordinary session.

The first probe did **not** complete file selection. The Go-to-Folder sheet was visible but empty because automation typed before the sheet field was focused. Consequently screenshots do not independently prove chip rendering, upload progress, removal, or preview. Those behaviors are therefore validated primarily by exact candidate source/oracle comparison below; the picker-selection portion of the matrix is marked inconclusive rather than passed.

A byte-for-byte corroborating screenshot (`screenshots/corroborating-upload-gates-slash-file.png`, provenance JSON beside it) from adjacent fleet47 lane `upload-gates-retry-residual`, using the same exact binary/commit, shows the `/file` completion row as lowercase `file` with no paperclip icon. This corroborates APC-009 but is not treated as a substitute for this lane's own runtime log.

## Mechanical candidate/fleet45 comparison

`candidate-fleet45-mechanical.json` is the central anti-staleness evidence. It hashes exact file contents at fleet45 and candidate using `git show`, and extracts focused `main.rs` functions by balanced braces.

Important results:

- `rust/crates/client/ui-conversation/src/units/u119a/service.rs`: byte-identical to fleet45
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`: byte-identical to fleet45
- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs`: byte-identical to fleet45
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs`: byte-identical to fleet45
- `rust/apps/dsh-gpui/src/main.rs`: changed overall, but the focused attachment functions are byte-identical to fleet45:
  - `add_composer_draft_files`
  - `pick_composer_files`
  - `pump_composer_uploads`
  - `refresh_composer_access`
  - `begin_text_submission`
  - `submit_composer_admission`
  - `remove_composer_attachment`
  - `retry_composer_upload`
  - `composer_prompt_parts`

Thus fleet45 conclusions were not blindly copied: the exact implementations implicated by the defects were mechanically compared and remain unchanged. The overall `main.rs` delta does not affect those focused functions.

## Mechanical oracle comparison

The oracle checkout is the same commit as fleet45, so oracle drift cannot explain any result. Exact oracle excerpts are in `oracle-excerpts.txt`; exact candidate excerpts are in `rust-excerpts.txt`. `usage-grep.json` records symbol-use searches showing that oracle-shaped gates/helpers exist but are not wired into the GPUI picker path.

Key mechanical mismatches:

1. Oracle `apply.ts:504-529` splits uploads/references and passes `ordinary = subagent === null` into `createDrafts`; candidate picker reads all paths into bytes and hard-codes upload-images `true` (`main.rs:1924-1951`, `main.rs:12324`). The correct Rust `classify_file_intake` helper exists at `u121a/apply.rs:563-630` but is unused by this path.
2. Oracle File command availability is `inputHub.canPickFiles(sessionId)` (`apply.ts:304-310`), backed by mounted input + `canAcceptDrop` + non-disabled file input (`view-binding.ts:109-117`, `InputBar.tsx:522-529`). Candidate unconditionally inserts synthetic `file` at `main.rs:13324-13335` and dispatches it at `main.rs:12793-12795` with no live gate.
3. Oracle file input/intake rejects noncontinuable subagents (`InputBar.tsx:247-250`, `InputBar.tsx:277`). Candidate drop derivation implements that gate (`u119c/input_bar.rs:246-250`), but clipboard image paste is emitted without it (`composer_view.rs:294-314`, forwarded at `u119c/input_bar.rs:659-661`) and picker dispatch bypasses it.
4. Oracle upload callbacks check operation identity (`service.ts:395` and related lines); candidate progress closure lacks the token check (`u119a/service.rs:827-839`).
5. Oracle throws for an image with a non-ready upload row (`service.ts:251-283`); candidate silently encodes inline when no ready receipt exists (`u119a/service.rs:483-494`).
6. Oracle echo/admission ownership uses pending submission + `nextPaint` + `onRetire` + settlement (`service.ts:285-319`, `service.ts:590-617`); candidate passes `on_retire: None` (`main.rs:1885-1911`) and removes admitted ids directly (`main.rs:13633-13770`).
7. Oracle uses Session-scoped access for prompt/cancel/upload (`InputBar.tsx:63-65`, `ui-session/index.ts:628-637`); candidate hard-codes prompt/cancel false (`main.rs:19198-19199`) and reads upload globally (`main.rs:12191-12194`).
8. Oracle File row has localized label + paperclip (`apply.ts:304-310`); candidate omits `file` from localization and glyph matches (`main.rs:13344-13347`, `main.rs:13455-13463`).
9. Oracle refusal tooltip is click-open (`ComposerAttachments.tsx:97-109`); candidate uses hover-only GPUI tooltip (`u146a/view.rs:684-693`, `u146a/view.rs:1216-1224`).
10. Oracle image lightbox focuses/traps close control (`ImageLightbox.tsx:40-72`); candidate focuses container and handles only Escape (`u146a/view.rs:313-336`, `u146a/view.rs:1366-1445`).

## Defect disposition

All 13 fleet45 attachment-picker defects remain **open/residual** at exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`. None was verified fixed. No additional regression was counted: the upload transport/provider code was already present in fleet45, so it is not a centraleb-introduced change even though transport details remain worth a separate upload-lane review.

See `defects.json` for exact reproduction steps, severity, candidate refs, oracle refs, and per-defect evidence mapping. See `pass-fail-matrix.json` for the machine-readable matrix.

## Artifact inventory

- `defects.json`: 13 open residual defects with reproduction and references
- `pass-fail-matrix.json`: pass/fail/inconclusive matrix
- `rust-excerpts.txt`: exact candidate source excerpts with line numbers
- `oracle-excerpts.txt`: exact oracle source excerpts with line numbers
- `candidate-fleet45-mechanical.json`: exact hash/function comparison proving residual implementations unchanged
- `usage-grep.json`: exact candidate symbol-use searches
- `binary-verification.json`: manifest/binary hash evidence
- `runtime-summary.json`: runtime launch/interaction summary
- `logs/runtime-actions.jsonl`: timestamped lock/launch/screenshot/action log
- `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log`: runtime process output
- `screenshots/`: exact runtime captures plus clearly marked corroborating screenshot
- `runtime_validate.py`, `extract_evidence.py`, `macgui.py`, `find-window.swift`, `seed-settings.json`: small reproducibility scripts/config only
- `commands.txt`: exact commands

Large runtime state, binaries, dependency trees, target directories, and isolated-home payload caches were not copied into artifacts. Temporary `/tmp/dsh47-attachment-picker-runtime` state was removed by the probe.
