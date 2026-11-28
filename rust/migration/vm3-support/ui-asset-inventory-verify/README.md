# UI asset inventory verification

Lane: `ui-asset-inventory-verify`

## Inputs and method

- Inventory under test: `/Users/devin/repos/deepseek-harness-gpui/rust/migration/asset-inventory.json` (`sha256` `9f0ab06a1e81e65670f6d6c4a84cddbd72c6f48eabeb47b550652846c7ec68a9`). The copy in the output worktree has the same digest.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness`.
- The validator is read-only. It enumerates tracked files with `git ls-files -- apps packages`, recomputes byte lengths and SHA-256 digests, and compares standalone visual assets, styles, locale data, and source-defined visual candidates. It does not compile either repository.

## Verified facts

1. `asset-inventory.json` is internally consistent and byte-exact against the oracle:
   - declared count `3608` equals entry count `3608`;
   - no duplicate paths, no paths outside `apps/` or `packages/`, no kind/extension mismatches;
   - all 3,608 oracle files exist;
   - zero byte-length or SHA-256 mismatches.
2. Standalone icon/image/illustration/font coverage is complete under the scanned extension set (`png/apng/webp/gif/jpg/jpeg/ico/icns/avif/bmp/cur/tiff/tif/svg/svgz/lottie/riv/glb/gltf/mp4/webm/mov/m4v` and `woff/woff2/ttf/otf/ttc/otc`):
   - oracle: 122 files = 92 SVG, 16 PNG, 9 WebP, 3 WOFF2, 1 ICO, 1 ICNS;
   - inventory: same 122 paths;
   - missing standalone assets: **none**;
   - extra standalone assets: **none**.
3. Stylesheet and locale crosschecks are exact for the tested selectors:
   - CSS: 278 oracle paths, 278 inventory paths, no missing/extra;
   - `.yaml`: 477 oracle paths, 477 inventory paths, no missing/extra;
   - locale-like JSON: 2,598 oracle paths, 2,598 inventory JSON paths, no missing/extra;
   - locale-like TS: 132 oracle paths, zero missing. The inventory has 133 TS entries; `packages/client/locale/src/css-modules.d.ts` is the one entry not matching the locale-name heuristic.
4. Two asset-adjacent tracked files are absent from the inventory:
   - `apps/web/public/manifest.webmanifest`, 567 bytes, `sha256` `0684508930a5e3b36e43afc1dc89252a95893a3d66cdfaccb453cc675012715b`. Its `icons` array references `icon-192.png`, `icon-512.png`, and `icon-maskable-512.png` at lines 9-27.
   - `packages/client/ui-theme/src/styles/Montserrat-OFL.txt`, 4,400 bytes, `sha256` `861d64229728cd65a98d119612c12769582574d1a092f0b63c8b0fd474e7065f`. Lines 1-4 identify it as the SIL Open Font License for the bundled Montserrat font software; `apps/web/vite.config.ts` lines 33-42 explicitly emit it beside the bundled brand font.
5. No extra inventory entry was found in the standalone visual, CSS, `.yaml`, or locale-JSON comparisons.

## Inference / broader interpretation

The inventory's standalone visual file coverage is complete, but it is not a complete catalog of source-defined icons, artwork, and illustrations if those are considered assets. The validator found 56 production-or-generator TypeScript/JavaScript candidates with literal `<svg`/`data:image` markers or artwork filenames that are absent from the inventory. 26 are high-confidence visual sources by name or artwork role; 26 are medium-confidence inline visual markup; 4 are low-confidence/non-client image-data references. This count is an upper-bound candidate set, not proof that every file must be cataloged.

High-confidence examples:

- `packages/client/ui-primitives/src/icons/artwork.ts` lines 1-5 describe the product icon set as SVG documents; `ICON_ARTWORK` begins at line 22. The file contains 108 literal `<svg` markers and is absent from the inventory.
- `packages/client/ui-primitives/src/code-file-icon-artwork.ts` lines 1-3 describe embedded square code-icon artwork; `CODE_FILE_ARTWORK` begins at line 11. It contains 15 literal `<svg` markers and is absent.
- `packages/client/ui-schedule/src/client/ScheduleEmptyIllustration.tsx` line 1 calls the file decorative document-and-clock artwork, and lines 12-15 return a 170x170 inline SVG. It is absent.
- `packages/client/ui-brand-official/src/client/home-whale/artwork.ts` lines 17-30 define `WHALE_ARTWORK` design parameters. It is absent despite the artwork filename.
- `apps/web/scripts/render-app-icons.ts` lines 1-17 document rendering committed web install icons, and lines 88-93 enumerate the output variants. The committed output PNGs are inventoried; the generator/provenance source itself is not.

The full candidate list is machine-readable in `asset-inventory-verification.json` and summarized row-per-file in `missing-assets.csv`. Rows whose `list` is `source_defined_visual_candidate_missing` are heuristic candidates, while `supplementary_missing` rows are the two concrete asset-adjacent omissions above.

Out of scope for the missing/extra verdict: dependency-supplied assets. In particular, `apps/web/katex-fonts.ts` lines 1 and 16-25 show that the browser bundle selects WOFF2 faces from the installed KaTeX distribution, and `apps/web/vite.config.ts` lines 9 and 174 install that plugin. Those font payloads live in dependencies rather than tracked `apps/`/`packages/` source files, so this report does not count them as inventory omissions; they still need separate native packaging validation.

## Artifacts

- `validate_asset_inventory.py` — self-contained read-only validator.
- `asset-inventory-verification.json` — full machine-readable report, including digest verification, missing/extra lists, counts, confidence, and caveats.
- `missing-assets.csv` — flat machine-readable missing list. There are no standalone visual missing/extra rows because those lists are empty.

## Reproduce

```sh
python3 rust/migration/vm3-support/ui-asset-inventory-verify/validate_asset_inventory.py \
  --oracle /Users/devin/repos/deepseek-harness \
  --inventory /Users/devin/repos/deepseek-harness-gpui/rust/migration/asset-inventory.json \
  --json-out rust/migration/vm3-support/ui-asset-inventory-verify/asset-inventory-verification.json \
  --csv-out rust/migration/vm3-support/ui-asset-inventory-verify/missing-assets.csv
```

The command prints the verdict object. Validation performed here printed: byte-exact inventory `true`, static icons/images/fonts complete `true`, supplementary asset files complete `false`, and broad source-defined visual catalog complete `false`.
