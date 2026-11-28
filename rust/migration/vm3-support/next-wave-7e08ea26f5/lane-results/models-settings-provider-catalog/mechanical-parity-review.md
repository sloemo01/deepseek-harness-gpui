# Mechanical parity review: Models settings/provider catalog

Scope required by the orchestrator: compare TS2RUST-preserved JSX structure, style/token inputs, assets/icons, and locale keys against the TypeScript/React oracle. This is separate from behavioral Host/store parity.

## Verdict

The mounted Rust implementation is **not a TS2RUST-preserved JSX conversion**. `rust/crates/client/ui-settings-models/src/units/u155c/section.rs` is a hand-composed GPUI approximation of the oracle. It preserves much of the state machine and copy key set, but not the exact JSX structure, style system, accessibility semantics, slot extensibility, or several control primitives. This is a residual mechanical parity defect, not fixed by this lane because a faithful conversion requires the centrally owned GPUI slot/composition and component conversion seams rather than another local parallel architecture.

## Exact mechanical conversion loss

| Oracle construct | Oracle evidence | Current Rust evidence | Loss |
|---|---|---|---|
| `ModelsSection` returns a structured `.section` with `.sectionHeader`, `.rows`, `.addBlock`, footer slot, and deletion `Modal` | `packages/client/ui-settings-models/src/client/ModelsSection.tsx:414`, `:722`, `:723` | `rust/crates/client/ui-settings-models/src/units/u155c/section.rs:638-1007` | Hand-rebuilt GPUI tree, not preserved JSX structure. HTML list semantics (`<ul>/<li>`), tabpanel structure, and primitive component boundaries are absent. |
| Provider-card child slot dispatch inside setup rows, normal rows, and catalog draft | `ModelsSection.tsx:452`, `:549`, `:660`; declared in `packages/client/ui-settings-models/src/client/index.ts:143-147` | `section.rs` has no `renderSlot` calls; `binding.rs:26-27` declares slot names only | `settings.models.provider-card` extensibility is not mounted. |
| Footer child slot dispatch | `ModelsSection.tsx:722`; `index.ts:143-147` | no footer dispatch in `section.rs` | `settings.models.footer` extensibility is not mounted. |
| Add-mode switch is oracle `SegmentedControl`, with disabled options and busy locking | `ModelsSection.tsx:577-607`, busy state at `:262-265` and `:371-373` | two ad hoc `small_button`s in `section.rs:771-800` | Primitive structure and styling lost; busy locking is not equivalent. |
| Hidden-but-mounted catalog/custom add panels preserve both drafts while switching | `ModelsSection.tsx:618`, `:673`, comments around `:385-393` in `ModelsSection.module.css` | inactive entity is simply not inserted as a child in `section.rs:818-879` | TS/React mounted-hidden panel structure is not preserved. |
| Catalog provider choice is a `<select>` whose options are addable rows | `ModelsSection.tsx:621-638` | vertical list of rows with per-row buttons in `section.rs:818-864` | Different control structure and interaction. |
| Add button uses `IconPlusOutlineRegular` at 14px | `ModelsSection.tsx:26`, `:715` | textual `format!("+ {}", copy.text("add"))` in `section.rs:906-908` | Oracle icon asset is not preserved. |
| Delete confirmation uses shared `Modal` and `Button` primitives | `ModelsSection.tsx:26`, `:723-759` | `onboarding_modal` plus ad hoc buttons in `section.rs:945-1006` | Shared primitive structure and exact modal class/footer composition are not preserved. |
| Saved notice is `role="status" aria-live="polite"` | `ModelsSection.tsx:423-425` | plain text container in `section.rs:690-702` | Live-region accessibility semantics are absent/approximated. |
| Credential dots expose `role="img"`, `aria-label`, and `title`; account signed-in state uses the same dot treatment | `ModelsSection.tsx:459-492` | dot-like GPUI rectangles and a `check-outline` icon in `section.rs:558-582` | Visual and accessibility structure differ. |
| Row cards use `.rowCard` module background/border radius/padding and `.rowHead` layout | `ModelsSection.module.css:53-84` | bottom-bordered hand layout in `section.rs:606-635` | Oracle geometry/token inputs are not mechanically transcribed. |
| Section spacing and typography come from `.section`, `.title`, `.intro`, `.notice`, `.savedNotice` | `ModelsSection.module.css:6-51` | ad hoc `gap(px(12.))`, `text_size(px(15.))`, etc. in `section.rs:644-663` | Some values resemble the oracle but are manually rekeyed rather than preserved as a style conversion. |
| Add card/button geometry comes from `.addBlock`, `.addActions`, `.addButton`, `.addCard`, `.setupCard` | `ModelsSection.module.css:351-413` | ad hoc `p(px(12.))`, rounded border, and generic 30px `small_button` in `section.rs:733-1006` | 44px dashed full-width add affordance and exact card padding/gap are not preserved. |
| Inputs/selects/editor/catalog rows use extensive shared CSS module geometry, focus rings, container queries, drag affordances, data-URI chevron, reduced-motion rules | `ModelsSection.module.css:239-350`, `:415-1095` | editors in `u155b`/`u155c` are independent GPUI compositions | Not a mechanical conversion of the oracle stylesheet. Even where palette token names correspond, geometry and state rules are approximate. |

## Inputs that do match mechanically

- Locale keys: `locale-key-verification.txt` shows 173/173 English oracle keys present in `rust/crates/client/ui-settings-models/src/units/u155b/copy_data.rs`, no extras, same order. The file header states it is generated from `packages/client/ui-settings-models/src/client/locales.ts`.
- Provider catalog enumeration/order: `provider-catalog-verification.txt` shows 42/42 providers in the same order in the Rust catalog and oracle generated provider data. NVIDIA is present with name `NVIDIA`, base URL `https://integrate.api.nvidia.com/v1`, and 20 chat models.

## Residual classification

Residual parity defect: **mechanical UI conversion loss** in the pre-existing native Models section, now visible because this lane mounted it. The correct long-term fix is a central TS2RUST-preserving GPUI conversion/composition seam for `ModelsSection.tsx`, `ProviderEditor.tsx`, `CustomProviderCard.tsx`, their CSS modules, primitives, icons, accessibility attributes, and slot dispatches. This lane deliberately did not invent another local slot system or rewrite the whole editor surface.
