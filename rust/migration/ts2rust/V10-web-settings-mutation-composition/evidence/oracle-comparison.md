# Oracle comparison: Settings mutation/composition

Oracle sources mechanically inspected:

- `packages/client/ui-settings-general/src/client/SettingsRoot.tsx` and `SettingsRoot.module.css`
- `packages/client/ui-settings/src/client/config-form.ts`
- `packages/client/ui-chat/src/client/settings/TranscriptViewRow.tsx`, `PerformanceUsageRow.tsx`, `PreferenceRow.tsx`, and `PreferenceRow.module.css`
- `packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx` (copy/namespace contract)
- `packages/client/ui-theme/src/client/AppearanceRow.tsx`, `FontSettingsGroup.tsx`, `FontSizeRow.tsx`, `FontFamilyRow.tsx` and their stylesheets
- `packages/client/locale/src/client/LanguageRow.tsx`
- `packages/client/ui-primitives/src/Menu.tsx`, `MenuRow.tsx`, `Menu.module.css`, and `ConnectionIndicator.tsx`

## Exact contracts carried forward

- Settings shell: sidebar launcher plus centered `role="dialog" aria-modal="true"` panel, mask click and Escape close paths, direct grid seats (`title`, `nav`, `header`, `options`), 824px width, `min(800px, viewport minus the 24px/frame inset)` height, 212px nav column, 54px header, independent nav/options scrolling, mobile full-viewport horizontal rail below 768px.
- Connection feedback: indicator lives beside the sidebar trigger rather than inside the dialog; connecting/reconnecting uses the warning pill and animated dots, disconnected is a retry button, recovered is a success confirmation. The browser implementation preserves the oracle's 800ms minimum connecting visibility and 2000ms recovery confirmation.
- General rows: oracle copy is resolved from the generated locale catalog (`chat`, `conversation`, `settings.locale`, `settings.theme`, `settings`). No hardcoded row titles/descriptions were introduced.
- Selector rows use the oracle's row/pill/menu geometry and state shape: `aria-haspopup="menu"`, keyboard-walked `role="menu"`/`menuitem` rows, selected check mark, focus return through the shared menu lifecycle, and selection writes immediately. Menu keyboard walking accepts both existing workspace menus and the exact `.st-menu` settings menus.
- Appearance uses the oracle's three Light/Dark/System cubes, exact copied SVG artwork, selected fill/border, and persisted-preference selection rather than resolved-system state.
- Font rows preserve the oracle composition: text font-size row with disclosure button; expanded text family, code family/size, terminal family/size; persisted displayed value; stepper min/max/specs and normalized comma-separated family input from ui-core; pending/read-only field state disables every mutation control consistently.
- Chat settings parsing and presentation consequences use `ChatSettings::from_value` and `presentation_policy_for`; folded-reply selection is omitted in Verbose exactly as the oracle row does.
- Busy Enter uses ui-core `resolve_submit_mode`: running + steer-capable Enter honors the preference, accelerated Ctrl/Cmd+Enter chooses the opposite, and otherwise queue is enforced.
- Settings write semantics mirror `ConfigFormController`: mutation ops are object-shaped `{op,path,value}` entries, revision is the latest accepted/pending effective revision, writes serialize, failed writes force a describe recovery, and only accepted readbacks update effective state.

## Browser-specific composition boundary

The modal is mounted through Leptos `Portal`, the browser host equivalent of the oracle's `createPortal` composition boundary, with `z-index:1000` preserving the visual/layering contract without handwritten JavaScript or a parallel portal runtime.

## Remaining exactness gaps

See `remaining-gaps.md`; the largest are transcript folding virtualization depth (folded groups are represented by policy/data attributes and compact visibility, not the complete oracle fold driver) and absence of the multi-section Settings composition for Models/Account/Agent presets in this lane.
