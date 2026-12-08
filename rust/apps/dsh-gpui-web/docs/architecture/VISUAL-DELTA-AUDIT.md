# Visual-delta audit: oracle vs native

Machine-driven audit of visual differences between the oracle web client and
the packaged native app. Method: computed-style extraction in the live oracle
(CDP + in-page evaluation, 1440x900), canonical token comparison against stock,
and pixel-level color measurement of native captures (pure-python PNG decode,
tolerance ±24 per channel). No eyeball-only claims: every verdict below carries
measured values.

Evidence raw data: `visual-delta-audit/` in this directory.

## 1. claude-style theme fidelity — the hoist question

**Question**: does claude-style actually apply its tokens in native; is the
tier-0 token hoist even happening for this plugin, or is it misclassified?

**Answer, machine-verified: the hoist input exists but nothing reaches the
native composition, because the plugin never activates in native — and even
if it did, tokens alone would not reproduce the Claude shell.**

### Measured facts

1. claude-style writes real canonical design tokens. Comparing computed
   values of all 238 `TOKEN_NAMES` variables on `body` in the live oracle,
   with and without the plugin: **41 of 238 `--dsw-alias-*` tokens differ**
   (`visual-delta-audit/token-diffs.json`). The most important:

   | token | claude-style | stock |
   |---|---|---|
   | `--dsw-alias-brand-primary` | `#d97757` | `#0f1115` |
   | `--dsw-alias-brand-primary-new-colorprimary-new-color` | `#d97757` | `#4176e6` |
   | `--dsw-alias-brand-text` | `#ffffff` | `#0f1115` |
   | `--dsw-alias-border-l1` | `#e9e9e9` | `#0000000a` |
   | `--dsw-alias-border-l2` | `#dedede` | `#0000001a` |
   | `--dsw-alias-border-l3` | `#cfcfcf` | `#0000001f` |
   | `--dsw-alias-bg-overlay` | `#ffffff` | `#e9ecf2` |

   So the plugin is not misclassified on the token dimension: it emits
   exactly the canonical alias tokens the tier-0 hoist
   (`platform/plugin_theme_native.rs` + `platform/plugin_theme.js`) is
   designed to mirror into the GPUI theme.

2. In the oracle the theme visibly applies: **992 pixels** within ±24 of the
   accent `#d97757` per 1440x900 frame at home and after-turn
   (`visual-delta-audit/accent-pixel-counts.json`), plus the asterisk/Claude
   branding, crab mascot, restyled composer and right-rail tiles
   (`visual-delta-audit/oracle-cs-home.png`).

3. In the packaged native app at the same surfaces with the plugin installed
   and active in the profile bundle: **0 accent pixels** at home and
   after-turn, 31 in the right-panel OS capture (a tiny leakage fragment,
   not a theme). Native renders purely stock chrome
   (`visual-delta-audit/native-cs-home.png`).

4. Why zero: the plugin **does not activate in the native runtime** — it is
   fail-closed as unsupported (matrix row: "Absent/fail-closed … Unsupported
   badge shown"). No activation → no token injection → nothing for the hoist
   to mirror. The hoist mechanism itself is sound in design: it scans
   plugin-injected `<style>` sheets and inline body/root styles for canonical
   token names, resolves computed values through a canvas probe, and applies
   them as GPUI `Theme` token overrides.

5. Even if activation were fixed, the token hoist would only recolor native
   chrome. The oracle Claude shell is a **DOM restructuring**: asterisk
   branding replacement, relocated composer with `Accept edits` footer,
   right-rail tile layout, pixel-crab mascot, custom caret engine, tab
   underline animations. None of that is expressible as `--dsw-alias-*`
   values. The plugin is correctly classified Hard-D in the matrix: its
   signature experience is inseparable from host-DOM mutation.

### Consequence for the build lanes

- Fixing activation for claude-style would produce a *native chrome recolor*
  (warm-orange brand accents on stock layout), not the Claude shell. If the
  product goal is the oracle shell, the path is State-2 region takeover or a
  declarative shell-contribution model — not the token hoist alone.
- The hoist itself is unproven in either direction for lack of an activating
  token-only market plugin. A cheap positive control: synthesize a fixture
  plugin that only writes `--dsw-alias-brand-primary` through an injected
  `<style>` tag, activate it, measure whether native chrome recolors. Until
  that control passes, every tier-0 claim in the plan is unverified.

## Surface audit status

Stock-surface extraction (home, transcript, composer, settings, plugins page)
is in progress; sections land here as they are measured.
