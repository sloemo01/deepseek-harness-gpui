# V9 native session reselection root cause and oracle comparison

## Scope

This lane verifies client-side workspace row projection, ordering, selection, same-title distinguishability, and composer placeholder state. It does not verify backend workspace invalidation (owned by vm4) and it does not claim a `session/follow` frame-restore defect.

## Client-side root cause

The native workspace tree treats a blank session as visible only when it is current. That behavior matches the TypeScript oracle (`packages/client/ui-workspace/src/client/tree.ts`, especially `sessionVisible` and `sectionMembers`). The oracle consequently shows both rows in the reported state:

- the new blank session as the localized `New Session` row;
- the completed untitled session as `Untitled`.

The oracle row-title rule is explicit in `packages/client/ui-workspace/src/client/rows/Rows.tsx`: blank rows use `session.new`; nonblank untitled rows use `session.untitled`. The native row renderer already implements the same rule in `rust/crates/client/ui-workspace/src/units/u165c/view.rs` around its `node.blank` title branch, so no new non-oracle label or badge was invented.

The native defect was in the GPUI shell projection before that renderer. Workspace currentness is derived from `retainedBy.mainView`, but retention publication can transiently contain both the newly acquired main reference and the previous main reference during a selection handoff. Native session metadata is stored in a `HashMap`; scanning it for the first `mainView` row is therefore nondeterministic. When the stale completed row won that scan, the genuinely current blank row was no longer considered current, was filtered out as a noncurrent blank session, and the group collapsed to one visible row. That exactly matches the observed client-side symptom shape: `default-workspace 1 session` with one `Untitled` even though the durable workspace record contained both a completed session and a blank session.

This is a row projection/selection defect. It does not by itself prove that `session/follow` restore is broken.

## Fix

`rust/apps/dsh-gpui/src/main.rs` now normalizes the shell-visible `mainView` marker while converting controller session metadata into workspace UI metadata:

- every stale `mainView` marker is removed during projection;
- only the shell's active session receives `mainView`;
- the current blank session therefore remains visible;
- the completed nonblank row remains visible independently;
- group count and ordering are derived from both rows, with the blank placeholder first as in the oracle.

The regression test constructs the reported two-session shape with a stale `mainView` marker on the completed row and the blank row as the active selection. It verifies that the blank row is the sole projected main row, the completed row is still present, the group count is two, and row order is blank first then completed even when recency alone would reverse them.

## Lifecycle hardening, not a follow-frame verdict

The oracle also owns `recentViews` retention (`packages/client/ui-workspace/src/client/recent-views.ts`): a nonblank session leaving the main view is retained without facets before the previous main reference is released, so its history remains resident. Native previously dropped the old main reference without any corresponding retention. That opened a zero-reference window in which the session controller could retire and dispose the resident session before reselection.

Native now keeps one bounded recent-view reference for the latest eligible nonblank session left by the main view. Eligibility matches the oracle basics: listed, nonblank, and not archived. The reference has no facets, and it is acquired before the old main owner is dropped. The regression test verifies that releasing the main reference leaves one connected `recentViews` reference and no retained facets.

This is narrower than the oracle's full attention/pin/host-limit policy. It is included as lifecycle alignment and race hardening; it is not evidence that the follow protocol or event replay frames are themselves broken.

## Composer placeholder comparison

The oracle does not derive hero copy from an empty transcript alone. `ConversationMainPanel.tsx` distinguishes a loading/settling existing session from hero state: hero requires no session or positive blank/open evidence, while an existing session with unknown blankness is settling. `ConversationContent.tsx` passes hero placeholder copy only in hero state; otherwise the ordinary composer placeholder applies.

Native previously allowed reset/submission-time placeholder writes to leave hero copy in place after reselection. Native now derives the mode each render from active-session presence, catalog blank evidence, live session blank/open state, and transcript rows:

- rows or any nonblank evidence imply session copy;
- no session or positive blank evidence implies hero copy;
- an existing session whose blankness is still unknown uses session copy rather than flashing hero copy.

Focused pure regression tests cover completed reselection before replay, unknown/loading blankness, stale blank metadata after rows restore, genuinely blank sessions, and live nonblank state winning during reselection.

## Evidence not available locally

The supplied central screenshot/recording paths under `/Users/devin/screenshots` and `/Users/devin/screencasts` do not exist on this VM, so this lane could not inspect or reproduce the live central artifact locally. No screenshot evidence is claimed.
