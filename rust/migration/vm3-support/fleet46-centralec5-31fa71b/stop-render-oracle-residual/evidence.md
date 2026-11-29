# stop-render-oracle-residual — fleet46 revalidation at 31fa71b

- Lane: `stop-render-oracle-residual`
- Candidate commit: `31fa71b4669701467269b310d760e99e69779a77` (verified present via `git cat-file -e`)
- Oracle: TypeScript/React at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged since fleet45)
- Validated: 2026-11-29T06:36Z, static-only (see rationale below)

## Verdict: FAIL — 4 residual defects, all carried over from fleet45 unchanged

### Binary freshness
Manifest `/Users/devin/dsh-fleet46-runtime/build-manifest.json` present, `candidate_commit` exactly
`31fa71b4669701467269b310d760e99e69779a77`, built 2026-11-29T06:28:47Z. Both binary sha256 values
verified against the manifest at 06:35:01Z (match). No process was launched: every lane check is
mechanically decidable from exact embedded source (SVG artwork strings are embedded verbatim in the
binary; denial facts are hardcoded constants), so runtime interaction cannot contradict the static
proof. Runtime lock `/tmp/dsh46-runtime-lock` therefore never needed; no other lane was disturbed.

### Key structural evidence

1. `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs` at 31fa71b is **byte-identical**
   to the fleet45 candidate `94dca89` (verified: `git show` both, `diff` empty, 1672 lines each).
   `rust/crates/ui-prelude/src/generated/icons.rs` is likewise byte-identical. Every input_bar/icons
   defect from fleet45 is therefore mechanically residual unless fixed elsewhere — and they are not,
   because the glyph, tooltip, and keyboard semantics live entirely in these two files.
2. `rust/apps/dsh-gpui/src/main.rs` differs between candidates, but the load-bearing lines did not
   change in behavior: `prompt_denied: false` / `cancel_denied: false` remain hardcoded at
   main.rs:19116-19117 and `refresh_composer_access` (main.rs:12111-12114) still projects only the
   global `fileUploads/upload` action; there is no `session/prompt` or `session/cancel` lookup
   anywhere in main.rs even though `ClientAccessState::resource(kind, id, action)` exists
   (remote-access u009a/mod.rs:556-561).

### Defect matrix (see result.json for full detail)

| # | Check | Result | fleet45 overlap |
|---|-------|--------|-----------------|
| 1 | Exact square stop rect x3/y3/10x10/rx3 in both seats | FAIL — both seats use `icon("stop-fill")`, an 11x11 rounded path spanning 2.5..13.5 (radius ~1); oracle-exact `composer-stop-exact` asset exists (icons.rs:785-789) but has zero consumers | residual |
| 2 | primaryStops derivation | PASS (input_bar.rs:179 ≡ InputBar.tsx:376) | still passing |
| 3 | interruptible independent-stop derivation | PASS (input_bar.rs:196-197 ≡ InputBar.tsx:383) | still passing |
| 4 | Stop/Send hidden when access excludes cancel/prompt | FAIL — owner facts hardcoded false; component plumbing (`show_primary` ternary, `!facts.cancel_denied` gate at input_bar.rs:1194) is oracle-shaped but inert | residual |
| 5 | primaryDisabled stop availability | PASS-WITH-CAVEAT (derivation matches; inputs hardwired) | unchanged |
| 6 | Tooltip stopKeys keycaps + joined accessible name | FAIL — `ComposerTooltip` is one SharedString, no keycap row, no `stopKeys` anywhere in main.rs/input_bar.rs | residual |
| 7 | Button aria/keyboard semantics | FAIL — click-only Stateful Divs, no focus handle, no Enter/Space, no aria-label/aria-busy; hidden label div is not an accessible name | residual |
| 8 | Mouse-down keepFocus + click-to-Stop wiring | PASS (input_bar.rs:1206-1211, 1255-1263) | still passing |

### Notable near-miss (not a fix)
input_bar.rs:953-963 added Enter/Space keyboard handling, but only for the **workspace-trigger input
seat**, not the stop/primary buttons — DEFECT-4 stands.

### Reproduction steps
- DEFECT-1: open a running ordinary session in dsh-gpui, inspect either stop glyph; compare 11x11
  rounded square vs oracle 10x10 rx3 rect. Static source decisive (embedded verbatim SVG).
- DEFECT-2: open a shared/read-only running Session whose access snapshot excludes session/prompt
  or session/cancel. Oracle hides Send/Stop; candidate cannot represent the denial so buttons stay
  visible and clickable.
- DEFECT-3: hover/focus Stop on a running composer; oracle tooltip reads "Stop generating Esc Esc"
  with two keycaps; candidate renders bare "Stop generating".
- DEFECT-4: Tab-navigate composer, press Enter/Space on Stop/Send; oracle native buttons activate,
  candidate controls are unreachable by keyboard.

### Exact commands
```
git cat-file -e 31fa71b4669701467269b310d760e99e69779a77
git show 31fa71b...:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs   (1672 lines)
git show 31fa71b...:rust/crates/ui-prelude/src/generated/icons.rs                   (879 lines)
git show 31fa71b...:rust/apps/dsh-gpui/src/main.rs                                  (23128 lines)
git show 94dca89...:<same three paths> ; diff vs candidate  # input_bar/icons IDENTICAL, main differs
grep -n cancel_denied|prompt_denied /tmp/f46_main.rs        # 19116/19117 hardcoded false
grep -rn composer-stop-exact|stopKeys /tmp/f46_main.rs /tmp/f46_input_bar.rs  # no consumers/stopkeys
shasum -a 256 /Users/devin/dsh-fleet46-runtime/dsh /Users/devin/dsh-fleet46-runtime/dsh-gpui  # match manifest
```
Oracle refs re-verified at oracle commit 4b399c39: InputBar.tsx:59,63-66,376,383,548-579;
Tooltip.tsx:217-224; apply.ts stopKeys injection.

Temp files under /tmp/f46_* and /tmp/f45_* removed after use. No product source edited; no commits.
