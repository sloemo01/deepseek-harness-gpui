# TS2RUST asset/icon/font conversion-loss lane

Baseline commit: `7e08ea26f59d760bd27f63eba118d3a09d0a669a`; fix commit: `9f8be33038b7a1a4bf0e0ba6244fe3db7b9e3722` on local branch `vm3rem2/ts2rust-asset-icon-font-loss`.

## Confirmed defect

The TS2RUST bundle pipeline preserved TypeScript source structure but had no visual-input manifest. In current main:

- 234 historical `ts2rust-ir.json` bundles scanned; 0 `assets.generated.json` files exist.
- 69 bundles contain direct asset or stylesheet imports.
- Only 1 direct asset import row was present as text (`../assets/breach-atlas.webp`), with no resolved path, bytes, digest, media type, or packaging inventory.
- 244 stylesheet import rows were present, but their CSS `url()` inputs were outside the TypeScript AST extraction and therefore absent.
- Baseline probe evidence: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-7e08ea26f5/lane-results/ts2rust-asset-icon-font-loss/baseline-probe-bundle/ts2rust-ir.json` lines 3177-3204 record `./assets/onboarding-recharge*.webp` only as module strings; line 711 records `./ChatView.module.css` only as a module string; line 13 records `@deepseek-ai/dsh-client-ui-theme/brand-font.css` only as a module string. `running-whale@2x.png` and the Montserrat files do not occur as extracted asset inputs.

This forced conversion lanes to rediscover/copy artwork manually, the exact hand-approximation risk the conversion rule forbids.

## Production oracle/Rust comparison

Existing already-copied production bytes are exact; the defect is extraction coverage, not corruption of those copies.

- 25/25 mapped oracle/Rust asset pairs byte-identical (`asset-byte-comparison.json`), including:
  - `packages/client/ui-theme/src/styles/montserrat-{light,regular,medium}.woff2` -> `rust/crates/ui-prelude/assets/fonts/`
  - `packages/client/ui-settings-account/src/client/assets/onboarding-*` -> `rust/crates/ui-prelude/assets/ui-settings-account/`
  - `packages/client/ui-chat/src/client/assets/running-whale@2x.png` -> `rust/crates/ui-prelude/assets/ui-chat/running-whale@2x.png`
  - `packages/client/ui-brand-official/src/client/assets/breach-atlas.webp` -> `rust/crates/ui-prelude/assets/ui-brand-official/breach-atlas.webp`
  - copied `cua-bundle`/`skill-badge` icon/docs/assets and desktop `welcome-brand.svg`
- Generated product icons: 106/106 glyph entries present, 106/106 exact for size/aspect plus both regular and medium SVG strings; effectively 212/212 evaluated SVG weight variants exact (`icon-comparison.json`).
- Fish logo: exact viewBox `(23.16, 17.04)` and exact generated SVG hash (`fish-logo-comparison.json`).
- Montserrat license file also byte-identical (`cmp` rc 0).
- `currentColor` artwork semantics are preserved in the exact generated SVG strings. GPUI's SVG element renders the SVG alpha mask using its text color, matching the oracle's monochrome current-color/mask uses; static multicolor onboarding SVGs are loaded through `img`, not converted to hand-drawn glyphs.

## Fix

`rust/tools/ts2rust_bundle.py` now emits deterministic `assets.generated.json` with:

- TypeScript asset imports: binding, exact specifier, suffix, extension, media type, resolved path, byte count, SHA-256.
- Stylesheet inputs: exact stylesheet specifier/path/digest, including workspace package subpaths such as `@deepseek-ai/dsh-client-ui-theme/brand-font.css` resolved to `packages/client/ui-theme/src/styles/brand-font.css`.
- CSS `url()` asset references resolved relative to the stylesheet, including `./montserrat-*.woff2` and `../assets/running-whale@2x.png`.
- Assigned-package asset inventory for icons/docs/public images/fonts even when not module-imported, with explicit `referenced` booleans.
- Coverage totals and explicit unresolved rows rather than silent drops.

`rust/tools/ts2rust-skeleton.mjs` bundle README and `rust/tools/TS2RUST.md` now require byte-exact asset use and explicit decisions for unresolved or unreferenced inventory rows.

## Probe evidence

The fixed probe (`probe-bundle/assets.generated.json`) extracted:

- 19/19 references resolved; ratio 1.0.
- 8/8 stylesheet inputs resolved; ratio 1.0.
- 19 unique visual assets with exact digests, including all 3 Montserrat fonts, 14 onboarding assets, running-whale, and breach-atlas.
- Package inventory: 27 files (the extra 8 are apps/web public/test assets intentionally exposed as inventory rather than silently omitted).
- Repeated generation produced identical SHA-256 output hashes (`probe-hashes-before.txt` == `probe-hashes-after.txt`).

Validation commands run:

```sh
python3 -m py_compile rust/tools/ts2rust_bundle.py
node --check rust/tools/ts2rust-skeleton.mjs
git diff --check
python3 rust/tools/ts2rust_bundle.py --assignments probe-assignments.json --lane asset-probe --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/dsh2-lane-ts2rust-asset-icon-font-loss --out probe-bundle
```

No cargo build/test was run.
