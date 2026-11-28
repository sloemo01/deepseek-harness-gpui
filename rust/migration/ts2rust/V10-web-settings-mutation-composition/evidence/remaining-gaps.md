# Remaining gaps

Runtime/API-key evidence is impossible in this lane execution: the shared VM target is concurrently occupied by other lanes, and the P0 operational notice explicitly froze further browser WASM runtime validation because shared-target lock/cache races were producing unreliable browser artifacts. No `DEEPSEEK_API_KEY`-backed live steer/session run was attempted. Evidence is therefore static, oracle-derived, unit/fixture, and compiler/test based.

Exactness gaps deliberately left after this highest-value mutation/composition slice:

1. Settings composition is General-first, as requested. The Rust browser modal has only the General nav cell; Models, Account, Agent presets, and other oracle sections are not yet composed even though portions of their client backends exist in `webclient/settings.rs`.
2. Transcript-view propagation is exact at the settings/policy boundary (`ChatSettings::from_value`, `presentation_policy_for`, transcript mode/step-grouping/live-detail attributes), but compact mode currently hides process/surface/reasoning rows at CSS level. The complete oracle fold driver, count badges, virtualized grouping animation, and verbose fold expansion behavior remain future transcript-lane work.
3. Menus reproduce oracle row/menu geometry, `role` semantics, typeahead/arrow walking, outside click/Escape lifecycle, and immediate writes in the browser shell. They use Leptos portals and fixed end-aligned trigger geometry rather than the oracle's CSS anchor-position implementation; browser edge cases such as zoom-specific anchor following may differ.
4. The connection indicator preserves the oracle's connection phases and timings for the settings describe/reconnect lifecycle. It does not subscribe to a separate continuous Host socket health plane; network health outside settings describe/reconnect attempts remains owned by the existing shell connection error surface.
5. Appearance/font persistence is wired and bounded. Font steppers do not yet use the oracle's press-and-hold repeat acceleration, and family inputs do not render the oracle's candidate autocomplete dropdown.
6. The implementation validates authoritative object readbacks for mutation ops. It does not subscribe to `settings/document-updated` externally driven updates in this lane; failed writes perform explicit recovery describe, while unrelated out-of-band edits require reload/reconnect.
7. No decorative rows were added. Settings General rows are limited to behavior represented in migrated Rust feature crates and copy dictionaries.

These gaps do not negate the lane objective: browser General settings are now real object-shaped revision-fenced mutations rather than read-only startup data, and chat-affecting mutations propagate through typed ui-core policy/composer behavior.
