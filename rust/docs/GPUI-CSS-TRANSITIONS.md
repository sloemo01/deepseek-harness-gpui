# Oracle Web CSS transitions

Source inventory for the [GPUI animation checklist](GPUI-KEYFRAMES-TODO.md). Entries record declarations, not verified ports. Match the state that changes each transitioned property, including the surrounding selectors and media overrides, before porting it.

In client styles, `--ds-ease-in-out` is `cubic-bezier(0.4, 0, 0.2, 1)`; theme transition durations are 100 ms (fast), 200 ms (default), and 300 ms (slow). Where the shorthand omits them, CSS defaults to `ease` and zero delay.

## [AccountNotifications.module.css](../../packages/client/ui-account-notifications/src/client/AccountNotifications.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 4 | `.card` | `transition: transform 250ms ease-out` | — |
| 6 | `.card` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [AgentPresetSection.module.css](../../packages/client/ui-agent-preset/src/client/AgentPresetSection.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 53 | `.card` | `transition: border-color .16s, background .16s` | — |
| 107 | `.brokenTip` | `transition: opacity .12s` | — |
| 330 | `.iconButton::after` | `transition: opacity .12s` | — |

## [AttachmentRail.module.css](../../packages/client/ui-attachment/src/AttachmentRail.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 48 | `.remove` | `transition: opacity 0.2s ease-in-out` | — |
| 86 | `.remove` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [FileCard.module.css](../../packages/client/ui-attachment/src/FileCard.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 84 | `.remove` | `transition: opacity 0.2s ease-in-out` | — |
| 121 | `.remove` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [ComposerAttachments.module.css](../../packages/client/ui-attachment/src/client/ComposerAttachments.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 84 | `.remove` | `transition: opacity 0.2s ease-in-out` | — |
| 121 | `.remove` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [ChatGroupSeat.module.css](../../packages/client/ui-chat/src/client/chat/ChatGroupSeat.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 5 | `.title` | `transition: color 100ms ease` | — |
| 52 | `.activityIcon, .chevron` | `transition: opacity 100ms ease` | — |
| 136 | `.title, .activityIcon, .chevron` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |
| 158 | `:global([data-chat-motion]) .content > [data-chat-flow-key]:not([data-chat-motion])` | `transition: margin-top 160ms cubic-bezier(0.4, 0, 0.2, 1)` | — |
| 163 | `:global([data-chat-motion]) .content > [data-chat-flow-key]:not([data-chat-motion])` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [ChatView.module.css](../../packages/client/ui-chat/src/client/chat/ChatView.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 113 | `.column[data-chat-motion] > :not([data-chat-motion]), .column[data-chat-motion] > :global([data-slot="conversation.chat.flow"]) > :not([data-chat-motion])` | `transition: margin-top 160ms cubic-bezier(0.4, 0, 0.2, 1)` | — |
| 118 | `.column[data-input-fold] > :not([data-chat-motion]), .column[data-input-fold] > :global([data-slot="conversation.chat.flow"]) > :not([data-chat-motion])` | `transition: none` | — |
| 125 | `.column[data-chat-motion] > [data-chat-flow-kind="turn-process"], .column[data-chat-motion] > :global([data-slot="conversation.chat.flow"]) > [data-chat-flow-kind="turn-process"]` | `transition: none` | — |
| 131 | `.column[data-chat-motion] > :not([data-chat-motion]), .column[data-chat-motion] > :global([data-slot="conversation.chat.flow"]) > :not([data-chat-motion])` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |
| 261 | `.runningDivider` | `transition: opacity 160ms ease` | `@media (prefers-reduced-motion: no-preference)` |
| 373 | `.asideSlot` | `transition: margin-inline-end var(--dsh-chat-end-reserve-transition, 0s)` | — |

## [MessageIconActions.module.css](../../packages/client/ui-chat/src/client/chat/MessageIconActions.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 43 | `[data-actions-reveal='hover'] .actions, :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering']):has( ~ :is([data-chat-flow-kind='user'], [data-chat-flow-kind='steering']) ) .actions` | `transition: opacity 80ms ease` | `@media (hover: hover)` |

## [MessageItem.module.css](../../packages/client/ui-chat/src/client/chat/MessageItem.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 84 | `.compactionButton` | `transition: color 100ms ease` | — |
| 214 | `.retrySummary::after` | `transition: transform 120ms ease` | — |
| 233 | `.compactionButton` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [TurnNavigator.module.css](../../packages/client/ui-chat/src/client/chat/TurnNavigator.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 98 | `.mark::before` | `transition: transform 140ms ease, background-color 140ms ease` | — |
| 155 | `.preview` | `transition: top 140ms cubic-bezier(0.2, 0.8, 0.2, 1)` | — |
| 215 | `.frame, .scroller, .mark::before, .markBusy::before, .preview` | `transition: none`; `scroll-behavior: auto` | `@media (prefers-reduced-motion: reduce)` |

## [TurnProcessNodeView.module.css](../../packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 1 | `.root` | `transition: color 100ms ease` | — |
| 30 | `.chevron` | `transition: transform 100ms ease` | — |
| 58 | `.root, .chevron` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [TurnTriggerNodeView.module.css](../../packages/client/ui-chat/src/client/chat/TurnTriggerNodeView.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 1 | `.root` | `transition: background-color 100ms ease` | — |
| 11 | `.header` | `transition: color 100ms ease` | — |
| 49 | `.root, .header` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [ConversationRoot.module.css](../../packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 564 | `.scrollBody` | `transition: padding-inline-end var(--dsh-chat-end-reserve-transition, 0s)` | — |

## [InputBar.module.css](../../packages/client/ui-conversation/src/client/skeleton/InputBar.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 102 | `.cardWorkspaceTrigger::after` | `transition: color 100ms ease` | — |
| 393 | `.primary` | `transition: background-color 100ms ease` | — |

## [ChangedFiles.module.css](../../packages/client/ui-deliverables/src/client/ChangedFiles.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 5 | `button.header` | `transition: background-color 120ms ease` | — |

## [Deliverables.module.css](../../packages/client/ui-deliverables/src/client/Deliverables.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 9 | `.file` | `transition: background-color 120ms ease` | — |

## [dockkit.module.css](../../packages/client/ui-dockkit/src/components/dockkit.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 105 | `.divider::after` | `transition: opacity 120ms ease-out` | — |
| 259 | `.stripTabs` | `scroll-behavior: smooth` | — |
| 666 | `.dockHintCard` | `transition: color 120ms ease-out, background-color 120ms ease-out, border-color 120ms ease-out` | — |
| 834 | `.floatResize::after` | `transition: opacity 120ms ease-out` | — |

## [JobsSection.module.css](../../packages/client/ui-jobs/src/client/JobsSection.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 70 | `.sectionChevron` | `transition: transform 120ms ease` | — |

## [AppFrame.module.css](../../packages/client/ui-layout/src/client/AppFrame.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 16 | `.frame[data-animating]` | `transition: grid-template-columns var(--ds-transition-duration-slow) var(--ds-ease-in-out)` | — |
| 22 | `.frame[data-dragging]` | `transition: none` | — |
| 54 | `.frame[data-animating]` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |
| 235 | `.frame[data-animating] .handle` | `transition: left var(--ds-transition-duration-slow) var(--ds-ease-in-out)` | — |
| 239 | `.frame[data-dragging] .handle` | `transition: none` | — |
| 244 | `.frame[data-rightbar-fullscreen], .frame[data-rightbar-fullscreen] .handle, .frame[data-rightbar-instant], .frame[data-rightbar-instant] .handle` | `transition: none` | — |
| 252 | `.frame[data-animating] .handle` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |
| 286 | `.frame[data-sidebar-drawer] .sidebarCol` | `transition: transform var(--ds-transition-duration-slow) var(--ds-ease-in-out)` | — |
| 298 | `.frame[data-sidebar-drawer][data-sidebar-collapsed] .sidebarCol` | `transition: transform var(--ds-transition-duration-slow) var(--ds-ease-in-out), visibility 0s linear var(--ds-transition-duration-slow)` | — |
| 306 | `.frame[data-sidebar-drawer][data-sidebar-instant] .sidebarCol` | `transition: none` | — |
| 310 | `.drawerMask` | `transition: opacity var(--ds-transition-duration-slow) var(--ds-ease-in-out)` | — |
| 348 | `.frame[data-sidebar-drawer] .sidebarCol, .frame[data-sidebar-drawer][data-sidebar-collapsed] .sidebarCol, .drawerMask` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [FeedbackDialog.module.css](../../packages/client/ui-message-feedback/src/client/FeedbackDialog.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 15 | `.chip` | `transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease` | — |
| 62 | `.detail` | `transition: border-color 120ms ease, box-shadow 120ms ease` | — |
| 101 | `.chip, .detail` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [ModelSelect.module.css](../../packages/client/ui-model-selection/src/client/ModelSelect.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 82 | `.chevron` | `transition: transform 120ms ease` | — |

## [PermissionSelect.module.css](../../packages/client/ui-permission-presets/src/client/PermissionSelect.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 78 | `.chevron` | `transition: transform 120ms ease` | — |

## [PlanPreview.module.css](../../packages/client/ui-plan/src/client/PlanPreview.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 2 | `.card` | `transition: background-color 120ms ease` | — |

## [PluginManagerPage.module.css](../../packages/client/ui-plugin-manager/src/client/PluginManagerPage.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 832 | `.guideChevron` | `transition: transform 160ms ease` | — |
| 1279 | `.detailsChevron` | `transition: transform 160ms ease` | — |
| 1321 | `.detailsChevron` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [Card.module.css](../../packages/client/ui-plugin-recommendations/src/client/Card.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 4 | `.details` | `transition: background-color 120ms ease` | — |

## [ConnectionIndicator.module.css](../../packages/client/ui-primitives/src/ConnectionIndicator.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 1 | `.indicator` | `transition: background-color 160ms ease-out, color 160ms ease-out, border-color 160ms ease-out, opacity 150ms ease-out` | — |
| 117 | `.indicator` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [DisclosureRow.module.css](../../packages/client/ui-primitives/src/DisclosureRow.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 30 | `.row` | `transition: color 100ms ease` | — |
| 80 | `.iconIdle` | `transition: opacity 100ms ease` | — |
| 86 | `.chevronHover` | `transition: opacity 100ms ease` | — |
| 112 | `.row` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [HoverCard.module.css](../../packages/client/ui-primitives/src/HoverCard.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 93 | `.preview` | `transition: opacity var(--dsh-hover-preview-fade) linear` | — |
| 117 | `.preview` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [QuotePreview.module.css](../../packages/client/ui-primitives/src/QuotePreview.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 102 | `.quoteMark, .closeMark` | `transition: opacity 120ms ease` | — |

## [SegmentedControl.module.css](../../packages/client/ui-primitives/src/SegmentedControl.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 22 | `.indicator` | `transition: transform 160ms ease` | — |
| 37 | `.tab` | `transition: color 120ms ease` | — |
| 77 | `.indicator, .tab` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [SegmentedTabs.module.css](../../packages/client/ui-primitives/src/SegmentedTabs.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 11 | `.indicator` | `transition: transform 180ms ease` | — |
| 22 | `.tab` | `transition: color 180ms ease` | — |
| 67 | `.indicator, .tab` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [Switch.module.css](../../packages/client/ui-primitives/src/Switch.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 33 | `.thumb` | `transition: transform 120ms ease` | — |

## [ZoomControls.module.css](../../packages/client/ui-primitives/src/ZoomControls.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 6 | `.panel` | `transition: opacity 160ms ease-in, transform 160ms cubic-bezier(0.4, 0, 1, 1)` | — |
| 31 | `.visible` | `transition: opacity 140ms ease-out, transform 180ms cubic-bezier(0.22, 1, 0.36, 1)` | — |
| 52 | `.panel, .visible` | `transition-duration: 0.01ms` | `@media (prefers-reduced-motion: reduce)` |

## [MarkdownText.module.css](../../packages/client/ui-primitives/src/markdown/MarkdownText.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 60 | `.markdown a, .markdown .fileLink` | `transition: box-shadow var(--ds-transition-duration) var(--ds-ease-in-out)` | — |

## [ScheduleCreateCard.module.css](../../packages/client/ui-schedule/src/client/ScheduleCreateCard.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 3 | `.card` | `transition: background-color 120ms ease` | — |

## [TaskManagerPage.module.css](../../packages/client/ui-schedule/src/client/TaskManagerPage.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 214 | `.searchField` | `transition: border-color 0.15s` | — |
| 887 | `.ruleValueFace` | `transition: background 0.15s` | — |
| 963 | `.ruleInput` | `transition: background 0.15s` | — |
| 1110 | `.instruction` | `transition: border-color 0.15s` | — |

## [DesktopOnboarding.module.css](../../packages/client/ui-settings-account/src/client/DesktopOnboarding.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 124 | `.page button` | `transition: background-color 120ms ease, color 120ms ease, opacity 120ms ease` | — |
| 145 | `.card` | `transition: background-color 120ms ease` | — |
| 169 | `.card::before, .card::after` | `transition: opacity 120ms ease, border-color 120ms ease` | — |
| 307 | `.page button, .card, .card::before, .card::after` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [ModelsSection.module.css](../../packages/client/ui-settings-models/src/client/ModelsSection.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 442 | `.customizedSummary::before` | `transition: transform 120ms ease` | — |
| 950 | `.customizedSummary::before, .switchThumb` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [SidebarRight.module.css](../../packages/client/ui-sidebar-right/src/client/shell/SidebarRight.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 71 | `.panel :global([data-dockkit-host='dock']), .panel :global([data-dockkit-empty]), .panel :global([data-dockkit-divider])` | `transition: transform var(--ds-transition-duration-slow) var(--ds-ease-in-out), visibility 0s linear var(--ds-transition-duration-slow)` | — |
| 81 | `.panel[data-sidebar-right-open] :global([data-dockkit-host='dock']), .panel[data-sidebar-right-open] :global([data-dockkit-empty]), .panel[data-sidebar-right-open] :global([data-dockkit-divider])` | `transition: transform var(--ds-transition-duration-slow) var(--ds-ease-in-out)` | — |
| 141 | `.panel :global([data-dockkit-host='dock']), .panel :global([data-dockkit-empty]), .panel :global([data-dockkit-divider]), .panel[data-sidebar-right-open] :global([data-dockkit-host='dock']), .panel[data-sidebar-right-open] :global([data-dockkit-empty]), .panel[data-sidebar-right-open] :global([data-dockkit-divider])` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [SidebarRoot.module.css](../../packages/client/ui-sidebar/src/client/SidebarRoot.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 28 | `:global([data-animating]:not([data-dragging])) .root` | `transition: width var(--ds-transition-duration-slow) var(--ds-ease-in-out)` | — |
| 140 | `.root.quietBars` | `transition: --dsh-scrollbar-thumb 200ms linear 500ms, --dsh-scrollbar-thumb-hover 200ms linear 500ms` | — |
| 150 | `.fading > *` | `transition: opacity 150ms var(--ds-ease-in-out)` | — |
| 874 | `:global([data-animating]:not([data-dragging])) .root, .wide, .fading > *, .railIn .iconButton, .railIn .newSessionRow > :global([data-slot='sidebar.session.action']) > *, .railIn .panelList, .railIn .footArea, .railIn .regionArea` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |
| 887 | `.root.quietBars` | `transition-duration: 0s` | `@media (prefers-reduced-motion: reduce)` |

## [SkillRow.module.css](../../packages/client/ui-skill/src/client/SkillRow.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 8 | `.row` | `transition: color 100ms ease` | — |
| 50 | `.iconIdle` | `transition: opacity 100ms ease` | — |
| 56 | `.chevronHover` | `transition: opacity 100ms ease` | — |
| 161 | `.inspectButton` | `transition: opacity 100ms ease` | — |
| 205 | `.row, .iconIdle, .chevronHover, .inspectButton` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [SubagentCatalog.module.css](../../packages/client/ui-subagent/src/client/SubagentCatalog.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 75 | `.switcherTrigger svg` | `transition: transform 120ms ease` | — |
| 321 | `.disclosure svg` | `transition: transform 120ms ease` | — |

## [SessionDropZone.module.css](../../packages/client/ui-subagent/src/client/sidebar-chat/SessionDropZone.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 18 | `.card` | `transition: color 120ms ease-out, background-color 120ms ease-out, border-color 120ms ease-out` | — |
| 73 | `.card` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [FontSizeRow.module.css](../../packages/client/ui-theme/src/client/FontSizeRow.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 162 | `.expander svg` | `transition: transform var(--ds-transition-duration-fast) var(--ds-ease-in-out)` | — |

## [QuestionToolRow.module.css](../../packages/client/ui-tool/src/client/tool/components/QuestionToolRow.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 1 | `.panelButton` | `transition: background 100ms ease` | — |

## [ToolRow.module.css](../../packages/client/ui-tool/src/client/tool/components/ToolRow.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 185 | `.inspectButton` | `transition: opacity 100ms ease` | — |

## [bash-sample.module.css](../../packages/client/ui-tool/src/client/tool/toolviews/bash-sample.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 94 | `.root` | `transition: color 100ms ease` | — |
| 110 | `.root` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |
| 145 | `.iconIdle` | `transition: opacity 100ms ease` | — |
| 151 | `.chevronHover` | `transition: opacity 100ms ease` | — |
| 212 | `.inspectButton` | `transition: opacity 100ms ease` | — |

## [TrajectoryTable.module.css](../../packages/client/ui-trajectory/src/client/TrajectoryTable.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 173 | `.table tbody tr:not([data-collapsed-summary]):not([data-virtual-spacer]):not([data-history-load])` | `transition: background-color 120ms var(--ds-ease-in-out), opacity 120ms var(--ds-ease-in-out)` | — |
| 235 | `.requestBoundaryControl::before` | `transition: background 120ms var(--ds-ease-in-out), box-shadow 120ms var(--ds-ease-in-out)` | — |
| 253 | `.requestBoundaryControl::after` | `transition: opacity 120ms var(--ds-ease-in-out), transform 120ms var(--ds-ease-in-out)` | — |
| 572 | `.eventColumn, .event, .requestBoundaryControl, .kindSlot, .kindTag, .kindTagIcon, .kindTagLabel, .turnLabelFull, .turnLabelCompact` | `transition-duration: 180ms`; `transition-timing-function: var(--ds-ease-in-out)` | `@media (prefers-reduced-motion: no-preference)` |
| 585 | `.eventColumn, .kindSlot` | `transition-property: width` | `@media (prefers-reduced-motion: no-preference)` |
| 590 | `.event` | `transition-property: padding-right, padding-left` | `@media (prefers-reduced-motion: no-preference)` |
| 594 | `.requestBoundaryControl` | `transition-property: left` | `@media (prefers-reduced-motion: no-preference)` |
| 598 | `.kindTag` | `transition-property: padding-right, padding-left` | `@media (prefers-reduced-motion: no-preference)` |
| 602 | `.kindTagIcon` | `transition-property: width, opacity, transform` | `@media (prefers-reduced-motion: no-preference)` |
| 606 | `.kindTagLabel, .turnLabelFull, .turnLabelCompact` | `transition-property: max-width, opacity` | `@media (prefers-reduced-motion: no-preference)` |
| 759 | `.table tbody tr[data-collapsed-summary]` | `transition: background-color 120ms var(--ds-ease-in-out)` | — |
| 1594 | `.thinkingChevron` | `transition: transform 120ms var(--ds-ease-in-out)` | — |
| 1993 | `.toolCatalogChevron` | `transition: transform 100ms var(--ds-ease-in-out)` | — |

## [TrajectoryTimeline.module.css](../../packages/client/ui-trajectory/src/client/TrajectoryTimeline.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 140 | `.lanes[data-animate-viewport='true'], .turnBoundaries[data-animate-viewport='true']` | `transition: left 180ms ease-out` | `@media (prefers-reduced-motion: no-preference)` |

## [TrajectoryToolbar.module.css](../../packages/client/ui-trajectory/src/client/TrajectoryToolbar.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 118 | `.controlTrack` | `transition: background-color 120ms var(--ds-ease-in-out)` | — |
| 129 | `.controlThumb` | `transition: transform 120ms var(--ds-ease-in-out)` | — |

## [QuestionComposer.module.css](../../packages/client/ui-user-questions/src/client/QuestionComposer.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 241 | `.optionRow` | `transition: background-color 120ms ease, border-color 120ms ease` | — |
| 320 | `.checkbox::before` | `transition: background-color 120ms ease, border-color 120ms ease` | — |
| 473 | `.customRow` | `transition: background-color 120ms ease, border-color 120ms ease` | — |
| 640 | `.optionRow, .customRow` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [Rows.module.css](../../packages/client/ui-workspace/src/client/rows/Rows.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 165 | `.arrow` | `transition: transform 150ms var(--ds-ease-in-out)` | — |
| 478 | `.arrow` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [WorkspaceBrowser.module.css](../../packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 81 | `.root:not(.rail) .sectionHeader.searchSpacingMotion` | `transition: margin-right 180ms var(--ds-ease-in-out), padding-inline 180ms var(--ds-ease-in-out), gap 180ms var(--ds-ease-in-out)` | — |
| 93 | `.sectionLabel` | `transition: max-width 180ms var(--ds-ease-in-out), margin-right 180ms var(--ds-ease-in-out), opacity 120ms var(--ds-ease-in-out), transform 180ms var(--ds-ease-in-out), visibility 0s linear` | — |
| 112 | `.sectionLabelHidden` | `transition-delay: 0s, 0s, 0s, 0s, 180ms` | — |
| 121 | `.searchSlot` | `transition: max-width 180ms var(--ds-ease-in-out), padding-left 180ms var(--ds-ease-in-out)` | — |
| 140 | `.headerActions` | `transition: max-width 180ms var(--ds-ease-in-out), opacity 120ms var(--ds-ease-in-out), transform 180ms var(--ds-ease-in-out), visibility 0s linear` | — |
| 156 | `.headerActionsHidden` | `transition-delay: 0s, 0s, 0s, 180ms` | — |
| 167 | `.search` | `transition: width 180ms var(--ds-ease-in-out), padding 180ms var(--ds-ease-in-out), border-color 180ms var(--ds-ease-in-out), background-color 180ms var(--ds-ease-in-out)` | — |
| 241 | `.searchInput` | `transition: opacity 120ms var(--ds-ease-in-out)` | — |
| 641 | `.root:not(.rail) .sectionHeader.searchSpacingMotion, .search, .sectionLabel, .searchSlot, .searchInput, .headerActions` | `transition: none` | `@media (prefers-reduced-motion: reduce)` |

## [ChangesTab.module.css](../../packages/experimental/client-ui-forge/src/client/ChangesTab.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 494 | `.chevron` | `transition: transform 120ms ease` | — |

## [Forge.module.css](../../packages/experimental/client-ui-forge/src/client/Forge.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 128 | `.chevron` | `transition: transform 120ms ease` | — |
| 347 | `.mergeCaret` | `transition: transform 120ms ease` | — |

## [WorktreeProgress.module.css](../../packages/experimental/client-ui-forge/src/client/WorktreeProgress.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 196 | `.chevron, .chevronOpen` | `transition: transform 120ms ease` | — |

## [WorktreeToggle.module.css](../../packages/experimental/client-ui-forge/src/client/WorktreeToggle.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 110 | `.chevron` | `transition: transform 120ms ease` | — |

## [ReviewPage.module.css](../../packages/experimental/client-ui-forge/src/client/review-page/ReviewPage.module.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 173 | `.chevron` | `transition: transform 120ms ease` | — |

## [timeline.css](../../packages/experimental/timeline/src/client/timeline.css)

| Line | Selector | Declaration | Condition |
| --- | --- | --- | --- |
| 24 | `.timeline-card-task` | `transition: background-color 120ms ease` | — |
| 60 | `.dsh-timeline :is(button,select,input,textarea),.timeline-dock-action` | `transition: background-color 120ms ease,border-color 120ms ease,color 120ms ease` | — |
| 61 | `.timeline-dock-action svg` | `transition: transform 180ms ease` | — |
| 93 | `.timeline-progress>span` | `transition: width 320ms cubic-bezier(.2,.8,.2,1),background-color 180ms ease` | — |
| 95 | `.timeline-progress[data-segmented]>[data-part]` | `transition: width 320ms cubic-bezier(.2,.8,.2,1),filter 120ms ease,box-shadow 120ms ease` | — |
| 153 | `.timeline-caret` | `transition: transform .16s ease` | — |
| 172 | `.timeline-dock-highlight` | `transition: opacity 120ms ease` | — |
| 187 | `.timeline-column-headers,.timeline-columns` | `transition: grid-template-columns 210ms cubic-bezier(.2,.8,.2,1)` | — |
| 241 | `:is(.timeline-discussion-history,.timeline-task-history)>summary` | `transition: background-color 140ms ease,color 140ms ease` | — |
| 349 | `:is(.dsh-timeline,.timeline-dock,.timeline-tool-update),:is(.dsh-timeline,.timeline-dock,.timeline-tool-update) *,:is(.dsh-timeline,.timeline-dock,.timeline-tool-update) *::before,:is(.dsh-timeline,.timeline-dock,.timeline-tool-update) *::after` | `transition: none`; `scroll-behavior: auto` | `@media (prefers-reduced-motion:reduce)` |
