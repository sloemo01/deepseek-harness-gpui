// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/browser-use/browser-use/src/brand.ts
pub fn browser_use_provider_name(name: String) -> BrowserUseProviderName {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/browser-use/browser-use/src/index.ts
impl BrowserUseRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn provider_name(&self) -> Option<BrowserUseProviderName> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, name: BrowserUseProviderName) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-approval/src/client/ApprovalCard.tsx
pub fn approval_card(props: FactoryComponentPropsOf<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-approval/src/client/ApprovalCard.tsx
pub fn approval_flow(props: FactoryComponentPropsOf<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-approval/src/client/ApprovalPanel.tsx
pub fn approval_panel(props: ApprovalComposerProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-approval/src/client/ApprovalWarning.tsx
pub fn approval_warning(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-approval/src/client/contract/slots.ts
pub fn settle_pending_composer(settle: serde_json::Value, failure_message: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-approval/src/client/contract/slots.ts
impl PendingApproval {
    pub fn new(session_id: SessionId, request: ApprovalPresentationRequest) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn answerable(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn answer(&self, outcome: ApprovalDecision) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn delegate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_delegation(&self, reason: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn abort(&self, reason: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn finish(&self, settle: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-approval/src/client/index.ts
pub async fn answer_approval(ctx: ClientContext, owner: ClientContext, request: ClientApprovalRequest, next: ClientApprovalNext, register_pending_interaction: PendingInteractionPublisher<PendingApproval>) -> ClientApprovalOutcome {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-approval/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-approval/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/apply.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ApprovalCommand.tsx
pub fn command_of(call: Option<ApprovalToolCall>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ApprovalCommand.tsx
pub fn approval_command(arg_0: PropsRuntime<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx
pub fn local_path_media_url(base: String, value: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx
pub fn process_reasoning(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx
pub fn noop() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatFlow.tsx
pub fn is_local_submission(item: PendingInput) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatFlow.tsx
pub fn is_transcript_echo(item: PendingInput) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatGroupSeat.tsx
pub fn same_live_process_title(left: LiveProcessTitle, right: LiveProcessTitle) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatGroupSeat.tsx
pub fn use_stable_live_process_title(desired: LiveProcessTitle, active: bool) -> LiveProcessTitle {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx
pub fn turn_data_of(node: Option<ChatNode>) -> Option<ConversationLocationDataStore<ConversationTurnDataMap>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx
pub fn turn_of(node: Option<ChatNode>) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub fn open_failure_message(error: serde_json::Value, fallback: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub fn observed_inputs(order: Vec<String>, nodes: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub fn chat_view(arg_0: ChatViewSlotProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ChatView.tsx
pub fn file_open_error_dialog(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/CompactionCommandCard.tsx
pub fn compaction_command_card(arg_0: CompactionCommandCardProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn as_record(value: serde_json::Value) -> Option<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn content_runs(content: serde_json::Value) -> Vec<ContentRun> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn unknown_blocks(content: serde_json::Value) -> Vec<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn bounded_text(text: String, t: Translate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn field_value(value: serde_json::Value, t: Translate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn source_fields(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn unknown_blocks(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn model_facing_content(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn opaque_body(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn instruction_changes(source: serde_json::Value) -> Option<Vec<InstructionChange>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn instruction_action(action: serde_json::Value, baseline: bool) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn instructions_body(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn catalog_entries(source: serde_json::Value) -> Option<Vec<CatalogEntry>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn catalog_body(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn snapshot_sections(source: serde_json::Value) -> Option<Vec<SnapshotSection>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn snapshot_body(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn notice_body(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn relay_body(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn relay_sender(source: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn recalled_sessions(source: serde_json::Value) -> Option<Vec<RecalledSession>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn recall_body(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn notice_summary(source: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextBody.tsx
pub fn context_body(form: serde_json::Value, props: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ContextInjectionRow.tsx
pub fn context_injection_row(arg_0: ContextInjectionRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageIconActions.tsx
pub fn message_icon_actions(arg_0: MessageIconActionsProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn content_parts(content: Vec<serde_json::Value>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn retry_seconds(milliseconds: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn failure_message(message: String, code: serde_json::Value, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn model_retry_item(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn turn_error_item(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn turn_max_tokens_item(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn no_message_source() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn user_style_bubble(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn pending_steering_bubble(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/MessageItem.tsx
pub fn pending_submission_bubble(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/QuotaNoticeHost.tsx
pub fn quota_notice_host(arg_0: QuotaNoticeHostProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ReasoningContent.tsx
pub fn default_reasoning_body(arg_0: ReasoningBodyProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ReasoningRow.tsx
pub fn first_line(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/ReasoningRow.tsx
pub fn latest_completed_paragraph_first_line(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/RunningWhaleTail.tsx
pub fn running_whale_tail() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn derive_stats(nodes: serde_json::Value) -> WindowStats {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn format_duration(ms: f64, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn cache_hit_percent(usage: TokenUsageProjection) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn billed_input_tokens(usage: TokenUsageProjection) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn exact_count(value: f64, t: Translate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn reading(first: String, second: Option<String>) -> Pick<PillContent, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn use_session_stats(use_chat: serde_json::Value, use_projection: UseProjection) -> WindowStats {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn decode_speed(stats: WindowStats, t: Translate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn plain_pill(arg_0: PillContent) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/StatsPills.tsx
pub fn dialog_pill(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/SystemPromptRow.tsx
pub fn system_prompt_row(arg_0: SystemPromptRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/TurnNavigator.tsx
pub fn preferred_scroll_behavior() -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/TurnNavigator.tsx
pub fn turn_navigator_rail(arg_0: TurnNavigatorProps, r#ref: ForwardedRef<TurnNavigatorHandle>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx
pub fn last_content(snapshot: ChatSnapshot, turn: f64, skip_warning: bool) -> Option<ChatNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/TurnTriggerNodeView.tsx
pub fn turn_trigger_node_view(arg_0: Pick<ChatNodeViewProps<String>, String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx
pub fn format_compact_count(value: f64, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx
pub fn format_exact_count(value: f64, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx
pub fn turn_usage_panel(arg_0: TurnUsagePanelProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/UserContent.tsx
pub fn user_content(arg_0: FactoryComponentPropsOf<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/compaction-preview.ts
pub fn compaction_rows(ctx: Context) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/compaction-preview.ts
pub fn summary_text(event: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
pub fn motion_enabled(element: HTMLElement) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
pub fn hidden_or_collapsing(element: HTMLElement) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
pub fn revealed_share(r#box: OwnedBox, progress: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
pub fn create_flow_motion(driver: Option<serde_json::Value>, folding_changed: serde_json::Value, before_instant_hide: Option<serde_json::Value>) -> FlowMotion {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
pub fn use_flow_transition(motion: Option<FlowMotionRows>, grow: bool) -> Option<HiddenTransition> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
pub fn use_flow_hidden(hidden: bool, reveal: serde_json::Value, motion: Option<FlowMotionRows>) -> RefObject<HTMLDivElement> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/flow-motion.ts
pub fn use_motion_hidden(r#ref: RefObject<Option<HTMLElement>>, hidden: bool, motion: FlowMotionRows) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub fn pad2(n: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub fn start_of_local_day(ms: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub fn ms_until_next_local_midnight(ms: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub fn format_run_duration(ms: f64, t: RunDurationTranslate) -> Vec<RunDurationPart> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub fn format_tokens_per_second(tps: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/message-chrome.ts
pub fn format_message_clock(time: f64, t: ClockTranslate, now: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/register-node-renderers.ts
pub fn register_chat_node_renderers(ctx: Context, performance_usage: ObservableSnapshot<PerformanceUsageMode>, presentation: ObservableSnapshot<ChatPresentationPolicy>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/render-entry.ts
pub fn chat_render_key(entry: RenderEntry) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/searchable-hidden.ts
pub fn use_searchable_hidden(hidden: bool, reveal: serde_json::Value, transition: Option<HiddenTransition>) -> RefObject<HTMLDivElement> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/stat-dialog.ts
pub fn use_stat_dialog() -> StatDialogSeat {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/step-process.ts
pub fn process_title(summary: ProcessActivitySummary, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
pub fn rect_bounds(rect: DOMRect) -> Bounds {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
pub fn intersects(a: Bounds, b: Bounds) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
pub fn same_range(a: Option<Range>, b: Option<Range>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
pub fn available(root: HTMLElement, target: Target) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
pub fn composer_seat(root: HTMLElement) -> Option<HTMLElement> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
pub fn visible_bounds(root: HTMLElement, source: HTMLElement, view: Window) -> Bounds {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-interaction.ts
pub fn use_text_interaction(root_ref: RefObject<HTMLElement>, surface_ref: RefObject<HTMLElement>, dispatch_interaction: Option<serde_json::Value>, registered_ids: Vec<String>) -> TextInteractionBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn excluded(element: Element) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn projected_boundary(node: Node) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn projected_separator(previous: Node, current: Node) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn projected_text(node: Text) -> ProjectedText {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn projected_fragment(node: Node) -> ProjectedFragment {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn projected_offset(projection: ProjectedFragment, container: Node, offset: f64) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn read_text_selection(root: HTMLElement, selection: Option<Selection>) -> Option<TextSelection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/text-selection.ts
pub fn selected_text(selection: TextSelection) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/token-format.ts
pub fn format_tokens(value: f64, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/token-format.ts
pub fn format_exact_tokens(value: f64, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/token-format.ts
pub fn rounded_percent_units(cache_read_tokens: f64, denominator: f64, decimal_places: serde_json::Value) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/token-format.ts
pub fn display_percent_units(units: f64, decimal_places: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/token-format.ts
pub fn format_cache_hit_percent(cache_read_tokens: f64, prompt_tokens: f64, decimal_places: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-assistant.ts
pub fn assistant_text(blocks: Vec<AssistantBlock>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-rail-items.ts
pub fn outline_entry(value: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-rail-items.ts
pub fn outline_entries(outline: serde_json::Value) -> Vec<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-rail-items.ts
pub fn merge_turn_rail_items(loaded: Vec<TurnNavigationItem>, outline: serde_json::Value) -> Vec<TurnRailItem> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-trigger.ts
pub fn record(value: serde_json::Value) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-trigger.ts
pub fn field(source: std::collections::HashMap<String, serde_json::Value>, key: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-trigger.ts
pub fn subagent_title(reason: serde_json::Value) -> ChatKey {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/turn-trigger.ts
pub fn turn_trigger_details(node: ContextMessageNode) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-calendar-day.ts
pub fn use_calendar_day() -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-chat-navigation.ts
impl ChatNavigation {
    pub fn new(viewport: ChatViewport, reading: ChatReading, input: ChatNavigationInput, on_busy_turn: serde_json::Value, on_history_intent: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_input(&self, input: ChatNavigationInput) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reader_interacted(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear_task(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_history_intent(&self, intent: HistoryIntent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request_history_check(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn check_history(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn consume_history(&self, mode: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reader_sampled(&self, sample: ReadingSample) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn content_committed(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reconcile(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn land_jump(&self, settle: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request(&self, jump: TurnJump) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_frame(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/chat/use-chat-navigation.ts
pub fn use_chat_navigation(viewport: ChatViewport, reading: ChatReading, input: ChatNavigationInput) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-chat-reading.ts
impl ChatReading {
    pub fn new(viewport: ChatViewport, store: PositionStore, state: ChatReadingState, on_change: serde_json::Value, follow: ScrollFollow) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pending(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn following_tail(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_store(&self, store: PositionStore) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn connect(&self, sampled: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pause_following(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn follow_tail(&self, behavior: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn follow_input_fold(&self, input: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind_folds(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn interrupt_follow(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn restore(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accept_navigation(&self, landing: ViewportLanding) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn preserve_position(&self, landing: ViewportLanding) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_resize(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_active_turn(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn commit(&self, landing: ViewportLanding, following_tail: bool, active_turn: Option<f64>, initialized: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, state: ChatReadingState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_pending(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/chat/use-chat-reading.ts
pub fn use_chat_reading(viewport: ChatViewport, store: PositionStore, initial_turn: Option<f64>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-chat-scroll.ts
pub fn use_chat_scroll(input: ChatScrollInput) -> ChatScrollState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
impl ChatViewport {
    pub fn attach(&self, list: HTMLElement, column: HTMLElement) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn detach(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn connect(&self, events: ViewportEvents) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_turns(&self, turns: ReturnType<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn latest_turn(&self) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spacer_height(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_spacer(&self, height: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind_reader(&self, reader: FoldReader) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn follow_input_fold(&self, follow: ScrollFollow, input: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fold_driver(&self) -> Option<InputFoldDriver> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reading_reference(&self) -> Option<HTMLElement> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn measure_closing(&self, element: HTMLElement) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn drop_closing(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn keep_above_closing(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_below(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reclaim_below(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn interrupt_follow(&self, follow: ScrollFollow) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn acknowledge(&self, metrics: ViewportMetrics) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_scroll(&self) -> Option<ViewportScroll> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn metrics(&self) -> Option<ViewportMetrics> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn anchor(&self, key: String, identity: String) -> Option<HTMLElement> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn capture_position(&self) -> Option<ChatScrollPosition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_visible_turn(&self, metrics: serde_json::Value) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scroll_to_turn(&self, turn: f64) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scroll_to_turn_at_or_after(&self, turn: f64) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn restore(&self, position: ChatScrollPosition) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_manual_paging(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_paging(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn paging_anchor(&self) -> Option<HTMLElement> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_preserving(&self, position: Option<ChatScrollPosition>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn measure_paging(&self, row: HTMLElement, position: Option<ChatScrollPosition>, previous_group: Option<serde_json::Value>) -> Option<PagingPosition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retain(&self, row: HTMLElement, position: Option<ChatScrollPosition>) -> Option<PagingPosition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retain_paging(&self, paging: PagingPosition) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop_preserving(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn preserving(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn preserve(&self) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_paging(&self, paging: Option<PagingPosition>) -> Option<PagingPosition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_paging(&self, paging: PagingPosition) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scroll_to_bottom(&self, follow: ScrollFollow, behavior: String) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn align(&self, row: HTMLElement, offset: f64, turn: Option<f64>) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn write(&self, target: f64, metrics: ViewportMetrics, turn: Option<f64>, anchor: Option<serde_json::Value>) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prune_history_scrolling(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn confirm_history_start(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn history_input_held(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn history_consumption(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_history_prepend(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_history_prepend(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn finish_history_prepend(&self) -> Option<ViewportLanding> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/chat/use-chat-viewport.ts
pub fn use_chat_viewport() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-disclosure.ts
pub fn use_disclosure(version: serde_json::Value) -> ReturnType<UseDisclosure> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-disclosure.ts
pub fn bind_disclosure(reset: ObservableSnapshot<f64>) -> UseDisclosure {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-process-scroll.ts
pub fn use_process_scroll(body_ref: RefObject<HTMLDivElement>, content_ref: RefObject<HTMLDivElement>, open: bool, grouped: bool) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-scroll-follow.ts
pub fn scroll_metrics(element: HTMLElement) -> ViewportMetrics {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-scroll-follow.ts
impl ScrollFollow {
    pub fn new(following: bool, threshold: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn for_element(element: HTMLElement) -> Option<ScrollFollow> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind(&self, element: HTMLElement) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn active(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn animating(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn near_bottom(&self, metrics: ViewportMetrics) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_following(&self, active: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sample(&self, metrics: ViewportMetrics, moved_by_reader: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle(&self, metrics: ViewportMetrics) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn jump(&self, element: HTMLElement, metrics: ViewportMetrics, top: f64) -> ViewportMetrics {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn to_bottom(&self, element: HTMLElement, metrics: ViewportMetrics, behavior: String) -> ViewportMetrics {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn interrupt(&self, element: HTMLElement, metrics: ViewportMetrics) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/chat/use-scroll-follow.ts
pub fn use_scroll_follow(initial: bool, threshold: f64) -> ScrollFollow {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-turn-data.ts
pub fn empty_source_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-turn-data.ts
pub fn empty_source_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/chat/use-turn-data.ts
pub fn use_turn_data_value<Key>(data: Option<ConversationLocationDataStore<ConversationTurnDataMap>>, key: Key) -> Option<Readonly<serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/assistant-content.ts
pub fn has_assistant_reply_content(blocks: Vec<AssistantBlock>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
pub fn is_settled_tool(block: ToolCallBlock) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/chat-nodes.ts
pub fn is_running_tool(block: ToolCallBlock) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/chat-visibility.ts
pub fn is_visible_chat_node(node: ChatNode) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/group-tree.ts
pub fn is_at_or_outside(node: Pick<ChatConversationViewNode, String>, position: ChatGroupTree) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_node_source_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_node_source_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_bottom_source_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_bottom_source_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_node_process_source_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_node_process_source_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_turn_node_source_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/snapshot.ts
pub fn empty_turn_node_source_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/turn-metrics.ts
pub fn usage_output_tokens(usage: serde_json::Value) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/turn-metrics.ts
pub fn assistant_step_reading(node: AssistantNode) -> StepReading {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/turn-process.ts
pub fn same_turn_process_spec(left: TurnProcessSpec, right: TurnProcessSpec) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/turn-process.ts
pub fn is_subagent_delegation_tool(name: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/contract/turn-process.ts
pub fn turn_process_always_open(node: Option<ChatNode>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn initial_state(turn: f64, step: f64) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn compact_blocks(blocks: Vec<Option<AssistantBlock>>) -> Vec<AssistantBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn block_is_visible(block: Option<AssistantBlock>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn has_visible_content(blocks: Vec<AssistantBlock>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn has_interruption_evidence(blocks: Vec<AssistantBlock>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn reset_for_retry(state: AssistantState) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn update_chunk(state: AssistantState, chunk: StreamChunk, seq: f64, time: f64) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn settle_message(state: AssistantState, r#match: ConversationMatch, event: SessionEvent<String>) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn closed_boundary(location: ConversationLocation) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn final_node(state: AssistantState, context: ConversationNodeContext<AssistantState>) -> Option<AssistantMessageNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn fallback_state(context: ConversationNodeContext<AssistantState>) -> Option<AssistantState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn project_assistant(context: ConversationNodeContext<AssistantState>) -> Option<AssistantProjection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn published_assistant_data(context: ConversationNodeContext<AssistantState>) -> Option<Readonly<AssistantChatData>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn assistant_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn assistant_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn assistant_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn assistant_definition_publication(r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn assistant_definition_build_location_data(context: serde_json::Value, scope: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn assistant_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/assistant.ts
pub fn register_assistant_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn same_references<T>(left: Vec<T>, right: Vec<T>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn cached_source<Key, Source>(sources: std::collections::HashMap<Key, Source>, key: Key, create: serde_json::Value) -> Source {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl<Value> MutableChatSource<Value> {
    pub fn new(read: serde_json::Value, label: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl TurnKindNodes {
    pub fn source(&self) -> ObservableSnapshot<Vec<serde_json::Value>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set(&self, node: ChatConversationViewNode) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn delete(&self, key: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read(&self) -> Vec<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl MutableChatNodeStore {
    pub fn get(&self, key: String) -> Option<ChatConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source(&self, key: String) -> ChatNodeSource {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bottom_source(&self, key: String) -> ObservableSnapshot<bool> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle_bottom(&self, turn_order: Vec<f64>, locations: ChatLocationNodeIndex) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn turn_data_source(&self, turn: f64, kind: Kind) -> ObservableSnapshot<Vec<serde_json::Value>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn turn_kind(&self, turn: f64, kind: String) -> TurnKindNodes {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_turn_kind(&self, previous: Option<ChatConversationViewNode>, next: Option<ChatConversationViewNode>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process_source(&self, key: String) -> ChatNodeProcessSource {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process(&self, key: String) -> Option<ChatTurnProcessPresentation> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn values(&self) -> Vec<ChatConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace(&self, nodes: Vec<ChatConversationViewNode>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn upsert(&self, nodes: Vec<ChatConversationViewNode>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn touch_processes(&self, turns: ReadonlySet<f64>, locations: ChatLocationNodeIndex) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace_processes(&self, order: Vec<String>, locations: ChatLocationNodeIndex) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_processes(&self, turns: ReadonlySet<f64>, locations: ChatLocationNodeIndex) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl MutableChatLocationIndex {
    pub fn get_turn(&self, turn: f64) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_step(&self, turn: f64, step: f64) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_position(&self, key: String) -> Option<GroupNodePosition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild(&self, order: Vec<String>, store: ChatNodeStore) -> Vec<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn touch(&self, nodes: Vec<ChatConversationViewNode>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn update_index<Key>(previous: std::collections::HashMap<Key, Vec<String>>, next_mutable: std::collections::HashMap<Key, Vec<String>>) -> std::collections::HashMap<Key, Vec<String>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl MutableTurnNavigationIndex {
    pub fn items(&self) -> Vec<TurnNavigationItem> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild(&self, timeline: ConversationTimelineSnapshot, locations: ChatLocationNodeIndex, nodes: ChatNodeStore) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn touch(&self, turns: ReadonlySet<f64>, locations: ChatLocationNodeIndex, nodes: ChatNodeStore) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn step_key(turn: f64, step: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn location_turn_status(location: ConversationLocation) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn process_presentation_input_changed(previous: Option<ChatNode>, next: ChatNode, structural: bool) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn turn_process_presentations(nodes: Vec<ChatConversationViewNode>) -> std::collections::HashMap<f64, TurnProcessPresentation> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn presentation_position(raw: ChatConversationViewNode, presentations: std::collections::HashMap<f64, TurnProcessPresentation>) -> PresentationPosition {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn ordered_visible_chat_nodes(nodes: Vec<ChatConversationViewNode>) -> Vec<ChatConversationViewNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn reference_message_seq(node: ChatConversationViewNode) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn following_recall(node: ChatConversationViewNode) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn with_reference_labels(node: ChatConversationViewNode, labels: Vec<String>) -> ChatConversationViewNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl ReferenceLabelProjector {
    pub fn replace(&self, nodes: Vec<ChatConversationViewNode>) -> Vec<ChatConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, upserts: Vec<ChatConversationViewNode>, store: ChatNodeStore) -> Vec<ChatConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn with_skill_names(node: ChatConversationViewNode, names: Vec<String>) -> ChatConversationViewNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn slash_entry_of(node: ChatConversationViewNode) -> Option<SlashEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn same_slash_entry(left: SlashEntry, right: SlashEntry) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl SkillNameProjector {
    pub fn replace(&self, nodes: Vec<ChatConversationViewNode>) -> Vec<ChatConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, upserts: Vec<ChatConversationViewNode>, store: ChatNodeStore) -> Vec<ChatConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert(&self, entry: SlashEntry) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove(&self, entry: SlashEntry) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn lower_bound(&self, seq: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run_end(&self, index: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run_start(&self, index: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assign_run(&self, start: f64, end: f64, names: std::collections::HashMap<String, Vec<String>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collect_around(&self, seq: f64, names: std::collections::HashMap<String, Vec<String>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn legacy_contribution(raw: ChatConversationViewNode) -> LegacyContribution {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn same_contribution(left: Option<LegacyContribution>, right: LegacyContribution) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl LegacySliceBuilder {
    pub fn replace(&self, nodes: Vec<ChatConversationViewNode>, timeline: ConversationTimelineSnapshot) -> LegacyConversationSlice {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, upserts: Vec<ChatConversationViewNode>, timeline: ConversationTimelineSnapshot) -> LegacyConversationSlice {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn index_contribution(&self, key: String, contribution: LegacyContribution) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_finalized(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_running(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_partial(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_timeline(&self, timeline: ConversationTimelineSnapshot) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> LegacyConversationSlice {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn update_contribution_index(index: std::collections::HashMap<String, LegacyContribution>, key: String, contribution: LegacyContribution, present: bool) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn finalized_contribution_changed(previous: Option<LegacyContribution>, next: LegacyContribution) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn running_contribution_changed(previous: Option<LegacyContribution>, next: LegacyContribution) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn partial_contribution_changed(previous: Option<LegacyContribution>, next: LegacyContribution) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
impl ChatSnapshotBuilder {
    pub fn new() -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace(&self, input: serde_json::Value) -> ChatSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, input: serde_json::Value) -> ChatSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn group_input(&self) -> ConversationGroupInput<ChatConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, timeline: ConversationTimelineSnapshot, legacy: serde_json::Value) -> ChatSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn turns_of(nodes: Vec<ChatConversationViewNode>) -> ReadonlySet<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn location_identity(location: ConversationLocation) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn chat_view_definition_create() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn chat_view_definition_is_active(snapshot: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/chat-snapshot-builder.ts
pub fn register_chat_conversation_view(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn command_from_run(r#match: ConversationMatch) -> CommandNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn command_from_done(r#match: ConversationMatch, previous: Option<CommandNode>) -> CommandNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn compact_source(event: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn compact_summary(r#match: Option<ConversationMatch>, checkpoint: ConversationMatch) -> CompactionSummaryNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn fallback_state(context: ConversationNodeContext<CommandState>) -> Option<CommandState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn update_compaction_state<State>(state: State, r#match: ConversationMatch) -> State {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn command_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn command_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn command_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn command_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/command.ts
pub fn register_command_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/common.ts
pub fn context_location(context: ConversationNodeContext) -> ConversationLocation {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/common.ts
pub fn location_coordinates(location: ConversationLocation) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/common.ts
pub fn chat_node<Kind>(context: ConversationNodeContext, kind: Kind, anchor_seq: f64, data: serde_json::Value, options: serde_json::Value) -> ChatNode<Kind> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/common.ts
pub fn coordinate(value: serde_json::Value) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
pub fn fallback_state(context: ConversationNodeContext<CompactionState>) -> CompactionState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
pub fn compaction_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
pub fn compaction_definition_start() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
pub fn compaction_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
pub fn compaction_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/compaction.ts
pub fn register_compaction_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn as_record(value: serde_json::Value) -> Option<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn read_string(record: std::collections::HashMap<String, serde_json::Value>, key: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn collect(source: std::collections::HashMap<String, serde_json::Value>, member: String, field: String) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn joined(names: Vec<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn context_form(source: serde_json::Value) -> Option<KnownContextForm> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn context_producer(source: serde_json::Value) -> ContextProducerView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn session_recall_labels(source: serde_json::Value) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn skill_invocation_name(source: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn to_assistant_blocks(content: Vec<ContentBlock>) -> Vec<AssistantBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn to_assistant_block(block: ContentBlock) -> AssistantBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn empty_assistant_block(block_type: String) -> AssistantBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn display_failure(failure: serde_json::Value) -> DisplayFailure {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/event-projection.ts
pub fn is_token_delta(chunk: StreamChunk) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/fallback.ts
pub fn unknown_fallback_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/fallback.ts
pub fn unknown_fallback_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/fallback.ts
pub fn unknown_fallback_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/fallback.ts
pub fn unknown_fallback_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/fallback.ts
pub fn register_unknown_conversation_fallback(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/group-tree-segments.ts
impl GroupTreeSegments {
    pub fn new(position: ChatGroupTree) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, previous: Option<ChatConversationViewNode>, next: Option<ChatConversationViewNode>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn in_latest(&self, turn: Option<f64>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle(&self, turn_order: Vec<f64>) -> Vec<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn opening_turn(&self, node: Option<ChatConversationViewNode>) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn last_opening_turn(&self) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adjust(&self, turn: f64, delta: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
pub fn materialize_pending(state: PendingState) -> Vec<InboxIdentity> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
pub fn without_inserted(claimed: ReadonlySet<String>, inserted: Vec<InboxIdentity>) -> ReadonlySet<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
pub fn apply_splice(previous: Option<ConversationPreviousContext<InboxState>>, splice: InboxSplice, seq: f64) -> InboxState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
pub fn inbox_definition(target: String) -> ConversationNodeDefinition<InboxState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inbox.ts
pub fn register_inbox_conversation_nodes(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inherited-history.ts
pub fn inherited_history_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inherited-history.ts
pub fn inherited_history_definition_start() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inherited-history.ts
pub fn inherited_history_definition_update() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inherited-history.ts
pub fn inherited_history_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/inherited-history.ts
pub fn register_inherited_history_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn is_compaction_checkpoint(event: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn context_message(event: Pick<ContextMessageNode, String>, message: Pick<ContextMessageNode, String>) -> ContextMessageNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn follows_process_evidence(location: ConversationLocation, reader: ConversationContextReader) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn message_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn message_definition_start(context: serde_json::Value, r#match: serde_json::Value, reader: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn message_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn message_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn developer_message_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn developer_message_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/message.ts
pub fn register_message_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn activity(name: String) -> RunningProcessActivity {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn normalize_live_tool_text(text: String) -> NormalizedDetail {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn normalize_live_tool_detail(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn argument_text_detail(args: ToolArgs, key: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn question_detail(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn live_reasoning_detail(nodes: Vec<ChatNode>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn live_tool_detail(name: String, args: ToolArgs) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts
pub fn process_activity(nodes: Vec<ChatNode>) -> ProcessActivitySummary {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn turn_of(node: ChatNode) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn reasoning(node: ChatNode) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn reply(node: ChatNode) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn same_summary(left: ProcessActivitySummary, right: ProcessActivitySummary) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn same_members(left: Vec<NodeReference>, right: Vec<NodeReference>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn structure_changed(previous: Option<ChatNode>, current: ChatNode) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn read_node(input: ProcessInput, key: NodeKey) -> ChatNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
impl ProcessGroup {
    pub fn new(key: GroupKey, turn: f64, members: Vec<NodeReference>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self, input: ProcessInput, closed: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
impl TurnGroups {
    pub fn new(turn: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn references(&self, key: NodeKey) -> Vec<RenderEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshots(&self) -> Vec<GroupSnapshot<ProcessGroupData>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self, input: ProcessInput, changed: ReadonlySet<NodeKey>) -> Vec<GroupSnapshot<ProcessGroupData>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild(&self, input: ProcessInput, added: ReadonlySet<NodeKey>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn extended_group(&self, members: Vec<NodeReference>, added: ReadonlySet<NodeKey>) -> Option<ProcessGroup> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn read_position(input: ProcessInput, key: NodeKey) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
impl ProcessState {
    pub fn accept(&self, input: ProcessInput) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn root_entries(&self, input: ProcessInput) -> Vec<RenderEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn output(&self) -> Option<GroupUpdate<ProcessGroupData>> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn process_group_definition_create() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn process_group_definition_update(context: serde_json::Value, input: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts
pub fn process_group_definition_build_groups(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/register.ts
pub fn register_conversation_nodes(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/request-prompt.ts
pub fn request_prompt_anchor(r#match: ConversationMatch, previous: Option<Readonly<RequestPromptState>>, is_initial: bool) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/request-prompt.ts
pub fn stable_request_prompt_anchor(context: ConversationNodeContext<RequestPromptState>, r#match: ConversationMatch, previous: Option<Readonly<RequestPromptState>>, is_initial: bool) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/request-prompt.ts
pub fn system_message_definition(inspect: SystemPromptInspector) -> ConversationNodeDefinition<SystemPromptState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/request-prompt.ts
pub fn request_prompt_definition(inspect: RequestPromptInspector) -> ConversationNodeDefinition<RequestPromptState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/request-prompt.ts
pub fn register_request_prompt_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
pub fn scheduled_node(r#match: ConversationMatch) -> Option<ModelRetryNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
pub fn is_closed(location: ConversationLocation) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
pub fn retry_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
pub fn retry_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
pub fn retry_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
pub fn retry_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/retry.ts
pub fn register_retry_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn json_arguments(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn root_call(r#match: ConversationMatch, previous: Option<ToolCallBlock>) -> StartedToolCall {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn apply_delta(state: ToolState, r#match: ConversationMatch) -> ToolState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn preparing_block(root: PreparingToolCall, current: Option<ToolCallBlock>) -> PreparingToolCall {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn root_result(r#match: ConversationMatch, previous: Option<StartedToolCall>) -> Option<ToolResultNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn child_call(r#match: ConversationMatch, data: DispatchData) -> StartedToolCall {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn child_result(r#match: ConversationMatch, data: DispatchData, previous: Option<ToolCallBlock>) -> ToolResultNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn location_turn(r#match: ConversationMatch) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn location_step(r#match: ConversationMatch) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn accepts_edge(state: ToolState, parent: String, child: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn update_dispatch(state: ToolState, r#match: ConversationMatch) -> ToolState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn project_block(block: ToolCallBlock, state: ToolState, interrupted_at: Option<serde_json::Value>, visited: serde_json::Value, depth: serde_json::Value) -> ToolCallBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn same_references<T>(left: Vec<T>, right: Vec<T>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn interruption(context: ConversationNodeContext<ToolState>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn fallback_state(context: ConversationNodeContext<ToolState>) -> Option<ToolState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn tool_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn tool_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn tool_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn tool_definition_publication(r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn tool_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/tool.ts
pub fn register_tool_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn last_step(context: ConversationNodeContext<TurnErrorState>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn end_failure(reason: TurnEndReason) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn failure_from(r#match: ConversationMatch) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn fallback_state(context: ConversationNodeContext<TurnErrorState>) -> Option<TurnErrorState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn turn_error_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn turn_error_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn turn_error_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn turn_error_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts
pub fn register_turn_error_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn last_step(context: ConversationNodeContext<TurnMaxTokensState>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn notice_anchor(context: ConversationNodeContext<TurnMaxTokensState>, seq: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn state_from(r#match: ConversationMatch) -> Option<TurnMaxTokensState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn turn_max_tokens_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn turn_max_tokens_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn turn_max_tokens_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn turn_max_tokens_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-max-tokens.ts
pub fn register_turn_max_tokens_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-navigation.ts
pub fn preview(parts: Iterable<String>, limit: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-navigation.ts
pub fn prompt_text(node: ChatNode) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-navigation.ts
pub fn response_text(node: ChatNode) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-navigation.ts
pub fn same_turn_navigation_item(left: Option<TurnNavigationItem>, right: Option<TurnNavigationItem>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-navigation.ts
pub fn turn_navigation_item(turn: f64, locations: ChatLocationNodeIndex, nodes: ChatNodeStore) -> Option<TurnNavigationItem> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process-presentation.ts
pub fn node_turn(node: Option<ChatNode>) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process-presentation.ts
pub fn same_presentation(left: Option<ChatTurnProcessPresentation>, right: Option<ChatTurnProcessPresentation>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process-presentation.ts
pub fn derive_presentation(turn: f64, locations: ChatLocationNodeIndex, nodes: ChatNodeStore) -> Option<ChatTurnProcessPresentation> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process-presentation.ts
impl ChatTurnProcessProjector {
    pub fn get(&self, node: Option<ChatNode>) -> Option<ChatTurnProcessPresentation> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace(&self, order: Vec<String>, locations: ChatLocationNodeIndex, nodes: ChatNodeStore) -> ReadonlySet<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update(&self, turns: ReadonlySet<f64>, locations: ChatLocationNodeIndex, nodes: ChatNodeStore) -> ReadonlySet<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set(&self, turn: f64, next: Option<ChatTurnProcessPresentation>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn event_turn(event: ConversationEvent) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn visible_chunk(chunk: StreamChunk) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn visible_assistant_event(event: ConversationEvent) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn process_evidence(event: ConversationEvent) -> Option<ProcessEvidence> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn durable_evidence_step(event: ConversationEvent) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn process_evidence_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn process_evidence_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn process_evidence_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn process_evidence_definition_publication() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn turn_location(context: ConversationNodeContext<TurnProcessState>) -> Option<TurnLocation> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn fallback_state(context: ConversationNodeContext<TurnProcessState>) -> Option<TurnProcessState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn is_final_assistant(data: Option<Readonly<AssistantChatData>>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn latest_answer(turn: TurnLocation) -> Option<Readonly<FinalAssistantChatData>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn process_spec(state: TurnProcessState, turn: TurnLocation) -> Option<TurnProcessSpec> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn update_process_state(state: TurnProcessState, event: ConversationEvent) -> TurnProcessState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn turn_process_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn turn_process_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn turn_process_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn turn_process_definition_publication(r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn turn_process_definition_build_location_data(context: serde_json::Value, scope: serde_json::Value, previous: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn turn_process_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-process.ts
pub fn register_turn_process(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn is_session_event(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_coordinates(event: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_location(context: ConversationNodeContext<TurnTailState>) -> Option<TurnLocation> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn has_text(data: AssistantChatData) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn tail_data(context: ConversationNodeContext<TurnTailState>) -> Option<TurnTailChatData> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_tail_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_tail_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_tail_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_tail_definition_publication(r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_tail_definition_build_location_data(context: serde_json::Value, scope: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn turn_tail_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/conversation-nodes/turn-tail.ts
pub fn register_turn_tail_conversation_node(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/fence/FenceLayers.tsx
pub fn math_fence_layer(arg_0: MathFenceLayerProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/fence/FenceLayers.tsx
pub fn diff_fence_layer(arg_0: DiffFenceLayerProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/fence/register.ts
pub fn register_fence_layers(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/file-path.ts
pub fn session_file_path(ctx: Context, session_id: SessionId) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/markdown-labels.ts
pub fn markdown_labels(t: serde_json::Value) -> MarkdownLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/model/steering-history.ts
impl SteeringHistory {
    pub fn reset(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, event: SessionEvent) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_splice(&self, arg_0: InboxSplice) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/model/tool-call-tree.ts
pub fn same_references<T>(left: Vec<T>, right: Vec<T>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/model/tool-call-tree.ts
impl ToolCallTree {
    pub fn reset(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, event: SessionEvent) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn project_nodes(&self, nodes: Vec<ConversationNode>) -> Vec<ConversationNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn project_running_calls(&self, calls: Vec<RunningToolCall>) -> Vec<RunningToolCall> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn project_block(&self, block: ToolCallBlock) -> ToolCallBlock {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accept_edge(&self, parent_call_id: String, sub_call_id: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn would_create_cycle(&self, parent_call_id: String, sub_call_id: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/performance-usage.ts
impl PerformanceUsagePolicy {
    pub fn new(host: ConfigForm<ChatSettings>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_mode(&self, mode: PerformanceUsageMode) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/client/presentation-policy.ts
pub fn with_timing(collapse_timing: CollapseTiming, folded_replies: FoldedReplies) -> Readonly<std::collections::HashMap<TranscriptViewMode, ChatPresentationPolicy>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/presentation-policy.ts
pub fn presentation_policy_for(mode: TranscriptViewMode, collapse_timing: CollapseTiming, folded_replies: FoldedReplies) -> ChatPresentationPolicy {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/presentation-policy.ts
pub fn derive_presentation_policy(mode: ObservableSnapshot<TranscriptViewMode>, collapse_timing: ObservableSnapshot<CollapseTiming>, folded_replies: ObservableSnapshot<FoldedReplies>) -> ObservableSnapshot<ChatPresentationPolicy> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/reasoning-text.ts
pub fn reasoning_text(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx
pub fn link_opening_row(arg_0: LinkOpeningRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx
pub fn performance_usage_row(arg_0: PerformanceUsageRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/settings/PreferenceRow.tsx
pub fn preference_row(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/settings/TranscriptViewRow.tsx
pub fn transcript_view_row(arg_0: TranscriptViewRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/stores.ts
pub fn stored_turn_process_entry(state: Readonly<ChatStoreState>, turn: f64) -> Option<Readonly<TurnProcessViewEntry>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/stores.ts
pub fn turn_process_open(state: Readonly<ChatStoreState>, spec: Pick<TurnProcessSpec, String>, default_open: bool) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/stores.ts
pub fn create_chat_store() -> EngineStoreHandle<ChatStoreState, ChatActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-chat/src/client/transcript-view.ts
impl TranscriptViewPolicy {
    pub fn new(host: ConfigForm<ChatSettings>, default_mode: TranscriptViewMode) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_mode(&self, mode: TranscriptViewMode) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_collapse_timing(&self, timing: CollapseTiming) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_folded_replies(&self, replies: FoldedReplies) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adopt(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-chat/src/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_notices_get_snapshot() -> Option<InputNotice> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_notices_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_block_get_snapshot() -> Option<ComposerBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_block_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_lexicon_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_lexicon_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_menu_launcher_get_snapshot() -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_menu_launcher_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_file_uploads_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn absent_file_uploads_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn host_path_bridge() -> Option<HostPathBridge> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn scoped_conversation(sessions: ISessions, id: SessionId) -> IConversation {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn concrete_conversation(ctx: Context) -> ConversationController {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/apply.ts
pub fn apply(ctx: Context, config: SyncedConfig<ConversationConfig>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/context-occupancy.ts
pub fn context_occupancy(pressure: Option<ContextPressureProjection>) -> Option<ContextOccupancy> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/contract/conversation.ts
pub fn conversation_context_key(kind: String, id: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/contract/request-inspection.ts
pub fn inspect_request_prompt(previous: Option<ConversationPromptSnapshot>, event: SessionEvent<String>, system: Option<SystemPromptNode>) -> RequestPromptInspection {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/contract/snapshot.ts
pub fn conversation_phase(session: SessionSnapshot, conversation: ConversationSnapshot) -> ConversationPhase {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/contract/system-prompt.ts
pub fn inspect_system_prompt(previous: Option<SystemPromptState>, event: SessionEvent) -> SystemPromptState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
impl ConversationUpdateError {
    pub fn new(rebuilt: bool, options: ErrorOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn empty_location_data() -> std::collections::HashMap<ConversationLocationDataScope, Option<ConversationLocationData>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn maximum_publication(left: ConversationPublication, right: ConversationPublication) -> ConversationPublication {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn start_seq(context: InternalContext) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn insertion_index(contexts: Vec<InternalContext>, seq: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn context_snapshot<State>(context: InternalContext) -> ConversationNodeContext<State> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn merge_matches(key: String, additions: Vec<ConversationMatch>, existing: Vec<ConversationMatch>) -> Vec<ConversationMatch> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn conversation_match(input: SessionEventLikeEntry, role: serde_json::Value, location: serde_json::Value) -> ConversationMatch {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn no_groups_entries() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn no_groups_for_target() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
impl ConversationNodeAssembler {
    pub fn new(event_definitions: ConversationEventDefinitions, view_definitions: ConversationViewDefinitions, group_definitions: ConversationGroupDefinitions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open_turn(&self) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace_window(&self, entries: Vec<SessionEventLikeEntry>, has_more: bool) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append(&self, record: SessionEventLikeEntry) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle_assistant(&self, attempt_id: LlmAttemptId, entry: Option<SessionAssistantSettlementEntry>) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prepend(&self, entries: Vec<SessionEventLikeEntry>, has_more: bool) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_registry(&self, entries: Vec<SessionEventLikeEntry>, has_more: bool) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush_replacement(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn recover_incremental(&self, error: serde_json::Value) -> Never {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_window(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush_incremental(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn activate_target(&self, target: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, target: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get(&self, target: Target) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn grouped(&self, target: Target) -> Option<ConversationGroupedView<ConversationGroupData<Target>>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn activity_targets(&self) -> ReadonlySet<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sorted_inputs(&self) -> Vec<SessionEventLikeEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn match_input(&self, input: SessionEventLikeEntry) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collect_input(&self, input: SessionEventLikeEntry, pending: std::collections::HashMap<String, Vec<PendingMatch>>) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch_input(&self, input: SessionEventLikeEntry, accept: serde_json::Value) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_context(&self, definition: ConversationNodeDefinition, id: String, key: String) -> InternalContext {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accept_match(&self, definition: ConversationNodeDefinition, id: String, r#match: ConversationMatch) -> ConversationPublication {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_pending_matches(&self, pending: std::collections::HashMap<String, Vec<PendingMatch>>, affected: std::collections::HashSet<InternalContext>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replay_contexts(&self, contexts: ReadonlySet<InternalContext>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_starts(&self, contexts: ReadonlySet<InternalContext>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replay_context(&self, context: InternalContext) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn index_target_context(&self, context: InternalContext) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mark_dirty(&self, context: InternalContext) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace_dependencies(&self, context: InternalContext, dependencies: std::collections::HashMap<String, Dependency>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replay_revised_dependents(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reader_for(&self, before_seq: f64, dependencies: std::collections::HashMap<String, Dependency>) -> ConversationContextReader {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn previous_context(&self, kind: String, before_seq: f64) -> Option<InternalContext> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn index_started_context(&self, context: InternalContext) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn index_started_contexts(&self, kind: String, additions: Vec<InternalContext>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replay_dependencies(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_match_locations(&self, changed_seqs: ReadonlySet<f64>) -> std::collections::HashSet<InternalContext> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn build_node(&self, context: InternalContext, target: String) -> Option<ConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace_view(&self, view: ViewState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_view(&self, view: ViewState, replacing: bool, nodes: Vec<ConversationViewNode>, changed_turns: Vec<f64>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_views(&self, updated: Vec<ViewState>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn build_target_nodes(&self, target: String, contexts: Option<Iterable<InternalContext>>) -> Vec<ConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn build_target_upserts(&self, target: String, contexts: Option<Iterable<InternalContext>>) -> Vec<ConversationViewNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn build_location_data(&self, context: InternalContext, scope: ConversationLocationDataScope, previous: Option<ConversationLocationData>) -> Option<ConversationLocationData> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace_location_data(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_dirty_location_data(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_view_builders(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn is_location_boundary(r#type: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembler.ts
pub fn require_state(definition: ConversationNodeDefinition, phase: String, state: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/assembly.ts
impl BoundConversation {
    pub fn new(feed: SessionEventSource, assembler: ConversationNodeAssembler, retained: ObservableSnapshot<bool>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn target(&self, target: Target) -> ObservableSnapshot<Option<serde_json::Value>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn activate(&self, target: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn follow(&self, retained: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fold_window(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace(&self, window: SessionEventWindow) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accept(&self, window: SessionEventWindow) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, publication: ConversationPublication) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_frame(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publishing(&self, operation: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_snapshot(&self, changed: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current_snapshot(&self) -> ConversationSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/assembly.ts
impl UiConversation {
    pub fn new(ctx: Context, sessions: ISessions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn binding(&self, source: serde_json::Value) -> ConversationBinding {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retained_conversation(&self, owner: SessionBinding) -> ObservableSnapshot<bool> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn image_url(&self, session_id: SessionId, attachment: ImageAttachmentRef) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn peek_image_url(&self, session_id: SessionId, attachment: ImageAttachmentRef) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn seed_image_url(&self, session_id: SessionId, attachment: ImageAttachmentRef, url: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inspect_system_prompt(&self, previous: Option<SystemPromptState>, event: SessionEvent) -> SystemPromptState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inspect_request_prompt(&self, previous: Option<ConversationPromptSnapshot>, event: SessionEvent<String>, system: Option<SystemPromptNode>) -> RequestPromptInspection {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn drop(&self, record: BindingRecord, release_scope: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/definition-registry.ts
impl<Definition> ConversationDefinitionRegistry<Definition> {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries(&self) -> Vec<Definition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn subscribe(&self, listener: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_definition(&self, key: String, definition: Definition, duplicate_message: String, effect_name: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/event-registry.ts
impl ConversationEventRegistry {
    pub fn register(&self, definition: ConversationNodeDefinitionInput) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_fallback(&self, input: ConversationNodeDefinitionInput) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fallback_entry(&self) -> Option<ConversationNodeDefinition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn for_event(&self, r#type: String) -> ReadonlySet<ConversationEventRoute> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, input: ConversationNodeDefinitionInput) -> ConversationNodeDefinition {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/event-registry.ts
pub fn assert_definition_target(definition: ConversationNodeDefinitionInput) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/group-registry.ts
impl ConversationGroupRegistry {
    pub fn new(ctx: Context, views: ConversationViewRegistry) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, definition: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn for_target(&self, target: String) -> Option<ConversationGroupDefinition> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
pub fn same_node_reference(left: NodeReference, right: NodeReference) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
pub fn same_entry(left: RenderEntry, right: RenderEntry) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
pub fn reuse_references<Value>(previous: Vec<Value>, next: Vec<Value>, equal: serde_json::Value) -> Vec<Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/group-store.ts
impl<Data> ConversationGroupStore<Data> {
    pub fn entries(&self) -> Vec<RenderEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn group_source(&self, key: GroupKey) -> ObservableSnapshot<Option<GroupSnapshot<Data>>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prepare_and_install(&self, update: GroupUpdate<Data>, read_node: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collect_root_groups(&self, entries: Vec<RenderEntry>) -> std::collections::HashSet<GroupKey> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collect_changes(&self, update: GroupUpdate<Data>) -> GroupChanges<Data> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/historical-images.ts
impl HistoricalImageCache {
    pub fn new(ctx: Context, sessions: ISessions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, session_id: SessionId, attachment: ImageAttachmentRef) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn peek(&self, session_id: SessionId, attachment: ImageAttachmentRef) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn seed(&self, session_id: SessionId, attachment: ImageAttachmentRef, url: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn load_canonical(&self, key: String, entry: ImageUrlEntry, attachment: ImageAttachmentRef) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_live(&self, key: String, entry: ImageUrlEntry) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind_scope(&self, binding: SessionBinding) -> std::collections::HashMap<String, ImageUrlEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, binding: SessionBinding, entries: std::collections::HashMap<String, ImageUrlEntry>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_url(&self, url: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/historical-images.ts
pub fn revoke_url(url: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/interaction-registry.ts
impl ConversationInteractionRegistry {
    pub fn register(&self, definition: TextInteractionDefinition) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch(&self, session_id: SessionId, gesture: TextInteractionGesture) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_snapshot(&self) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
impl MutableLocationDataSource {
    pub fn new(store: MutableLocationDataStore, key: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
impl MutableLocationDataStore {
    pub fn new(mark_dirty: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get(&self, key: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source(&self, key: String) -> ConversationLocationDataSource<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove(&self, owner: String, key: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set(&self, owner: String, key: String, value: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace(&self, entries: std::collections::HashMap<String, OwnedLocationData>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn changed(&self, key: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
pub fn payload_coordinates(event: SessionEventLike) -> Coordinates {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
pub fn same_references<T>(left: Vec<T>, right: Vec<T>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
pub fn same_step(left: Option<StepLocation>, right: StepLocation) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
pub fn same_turn(left: Option<TurnLocation>, right: TurnLocation) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
pub fn same_location(left: Option<ConversationLocation>, right: Option<ConversationLocation>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
impl ConversationLocationIndex {
    pub fn snapshot(&self) -> ConversationTimelineSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn take_changed_turns(&self) -> Vec<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace_data(&self, entries: Vec<serde_json::Value>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_data(&self, changes: Vec<ConversationLocationDataChange>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_data(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn location_of(&self, event: SessionEventLike) -> ConversationLocation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild(&self, entries: Vec<SessionEventLikeEntry>) -> ReadonlySet<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append_boundary(&self, event: SessionEvent) -> ReadonlySet<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append_non_boundary(&self, event: SessionEventLike) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_assistant_transients(&self, events: Vec<AssistantLiveChunkEvent>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_assistant_settlement(&self, event: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn index_turn_seq(&self, turn: f64, seq: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn turn_data(&self, turn: f64) -> ConversationLocationDataStore<ConversationTurnDataMap> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn step_data(&self, turn: f64, step: f64) -> ConversationLocationDataStore<ConversationStepDataMap> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mutable_turn_data(&self, turn: f64) -> MutableLocationDataStore {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mutable_step_data(&self, key: String) -> MutableLocationDataStore {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_data_store(&self, turn: f64) -> MutableLocationDataStore {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn store_for(&self, data: ConversationLocationData) -> MutableLocationDataStore {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, seq: f64) -> ConversationLocation {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
pub fn step_data_key(turn: f64, step: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/location-index.ts
pub fn require_step(data: ConversationLocationData) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
impl UserTextTransformError {
    pub fn new(rule_id: String, cause: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
impl UserTextDocument {
    pub fn evaluate(&self, input: UserTextDocumentInput, rules: Vec<UserTextRule>) -> Vec<UserTextNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prepare(&self, input: UserTextDocumentInput, rules: Vec<UserTextRule>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reconcile(&self, input: UserTextDocumentInput, matchers: Vec<Matcher>) -> Vec<UserTextNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn facts_changed(reads: std::collections::HashMap<FactKey, serde_json::Value>, input: UserTextDocumentInput) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn with_facts<T>(input: UserTextDocumentInput, reads: std::collections::HashMap<FactKey, serde_json::Value>, run: serde_json::Value) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn next_candidate(traversal: Traversal, input: UserTextDocumentInput, cursor: f64) -> Option<UserTextNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn validate_candidate(text: String, rule_id: String, from: f64, node: UserTextNode) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn merge_queries(previous: Vec<Query>, added: Vec<Query>) -> Vec<Query> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn text_node(text: String, start: f64, end: f64) -> UserTextNode<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn align_nodes(output: Vec<UserTextNode>, previous: Vec<UserTextNode>, input: Vec<UserTextNode>) -> Vec<UserTextNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn equal_elements(left: Vec<UserTextNode>, right: Vec<UserTextNode>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn equal_node(left: UserTextNode, right: UserTextNode) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-document.ts
pub fn equal_json(left: serde_json::Value, right: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/conversation/user-text-registry.ts
impl UserTextRegistry {
    pub fn register(&self, rule: UserTextRule) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_evaluator(&self) -> UserTextEvaluator {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_snapshot(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/conversation/view-registry.ts
impl ConversationViewRegistry {
    pub fn register(&self, definition: ConversationViewDefinition) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/draft.ts
pub fn resolve_draft_input(input: DraftInput) -> DraftSnapshot {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/draft.ts
pub fn parse_stored_draft(value: serde_json::Value) -> Option<DraftSnapshot> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/draft.ts
pub fn snapshot_draft(text: String, occurrences: Vec<Occurrence>, command_token: Option<String>, quotes: Vec<DraftQuote>) -> DraftSnapshot {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/draft.ts
pub fn copy_reference(reference: DraftReference) -> DraftReference {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/image-labels.ts
pub fn image_size_text(bytes: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/image-labels.ts
pub fn attachment_error_text(t: Translate<ConversationKey>, reason: String, limits: Option<ImageAttachmentLimits>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/blocks.ts
impl ComposerBlockRegistry {
    pub fn set(&self, session_id: SessionId, block: Option<ComposerBlock>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn store_for(&self, session_id: SessionId) -> SnapshotStore<Option<ComposerBlock>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn forget(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/decorations.ts
pub fn path_end(draft: String, start: f64, token: String) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/decorations.ts
pub fn scan_text_refs(draft: String, lexicon: std::collections::HashMap<String, Vec<String>>) -> Vec<TextRefRange> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/CommandChip.tsx
pub fn command_chip(arg_0: CommandChipProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx
pub fn composer_content_editable(arg_0: ComposerContentEditableProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/DecoratorPortals.tsx
pub fn decorator_portals(arg_0: DecoratorPortalsProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/DraftEditor.tsx
pub fn draft_editor(arg_0: DraftEditorProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/QuoteNode.tsx
pub fn quote_node_view(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/QuoteNode.tsx
impl QuoteNode {
    pub fn get_type() -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clone(node: QuoteNode) -> QuoteNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn import_json(json: SerializedQuoteNode) -> QuoteNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(text: String, labels: QuoteNodeLabels, summary: Option<QuoteSummary>, key: Option<NodeKey>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn export_json(&self) -> SerializedQuoteNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_dom(&self, config: EditorConfig) -> HTMLElement {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_dom(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_inline(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_keyboard_selectable(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_text_content(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_quote_text(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_quote_summary(&self) -> Option<QuoteSummary> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_labels(&self, labels: QuoteNodeLabels) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decorate(&self, editor: LexicalEditor) -> JSX::Element {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/editor/QuoteNode.tsx
pub fn create_quote_node(text: String, labels: QuoteNodeLabels, summary: Option<QuoteSummary>) -> QuoteNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/QuoteNode.tsx
pub fn is_quote_node(node: Option<LexicalNode>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/ReferenceChip.tsx
pub fn reference_chip(arg_0: ReferenceChipProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/chip-node.tsx
impl ReferenceChipNode {
    pub fn get_type() -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clone(node: ReferenceChipNode) -> ReferenceChipNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn import_json(json: SerializedReferenceChipNode) -> ReferenceChipNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(insert: serde_json::Value, invalid: serde_json::Value, key: Option<NodeKey>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn export_json(&self) -> SerializedReferenceChipNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_dom(&self, config: EditorConfig) -> HTMLElement {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_dom(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_inline(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_keyboard_selectable(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_text_content(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_invalid(&self, invalid: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_invalid(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_source(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_reference(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_label(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_appearance(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decorate(&self) -> JSX::Element {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/editor/chip-node.tsx
pub fn create_reference_chip_node(insert: ReferenceInsert) -> ReferenceChipNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/chip-node.tsx
pub fn is_reference_chip_node(node: Option<LexicalNode>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx
impl CommandChipNode {
    pub fn get_type() -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clone(node: CommandChipNode) -> CommandChipNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn import_json(json: SerializedCommandChipNode) -> LexicalNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(claim: CommandClaim, key: Option<NodeKey>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn export_json(&self) -> SerializedCommandChipNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_dom(&self) -> HTMLElement {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_dom(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_inline(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_keyboard_selectable(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_text_content(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_claim(&self) -> CommandClaim {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decorate(&self) -> JSX::Element {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx
pub fn create_command_chip_node(claim: CommandClaim) -> CommandChipNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx
pub fn is_command_chip_node(node: Option<LexicalNode>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx
pub fn release_chip(chip: CommandChipNode) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-node.tsx
pub fn register_command_chip_seat(editor: LexicalEditor) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-selection.ts
pub fn command_chip_beside_caret(is_backward: bool) -> Option<CommandChipNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-selection.ts
pub fn deletion_direction(input_type: String) -> Option<bool> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/command-chip-selection.ts
pub fn register_command_chip_selection(editor: LexicalEditor) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn is_composing_event(event: KeyboardEvent, recently_composing: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn is_apple_platform() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn dom_caret_touches(element: HTMLElement, backward: bool) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn caret_at_draft_end(editor: LexicalEditor) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn adjacent_quote(editor: LexicalEditor, backward: bool) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn line_leading_quote_before_selection(editor: LexicalEditor) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn move_before_quote(editor: LexicalEditor, event: KeyboardEvent) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn move_past_quote(editor: LexicalEditor, event: KeyboardEvent) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn move_to_line_boundary(editor: LexicalEditor, event: KeyboardEvent, recently_composing: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/keymap.ts
pub fn register_composer_keymap(editor: LexicalEditor, handlers: ComposerKeymapHandlers) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/projection.ts
pub fn composer_layout() -> ComposerLayout {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/projection.ts
pub fn detect_offset_of_clipboard_offset(layout: ComposerLayout, clipboard_offset: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/projection.ts
pub fn detect_offset_of_point(layout: ComposerLayout, point: Point) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/projection.ts
pub fn project_composer(id_of: serde_json::Value) -> EditorProjection {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/reference-activation.ts
pub fn register_reference_activation(editor: LexicalEditor, open: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/runtime.ts
pub fn append_paragraphs(text: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/runtime.ts
impl DraftEditorRuntime {
    pub fn new(deps: DraftEditorRuntimeDeps) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn projection(&self) -> EditorProjection {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_edit(&self, r#fn: serde_json::Value, tag: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn after_update(&self, r#fn: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_lexicon_subscription(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_projection(&self) -> EditorProjection {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn occurrence_id_of(&self, key: NodeKey) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_draft(&self, text: String, undoable: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append_draft(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn paste(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn caret_span(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace_text(&self, span: DetectSpan, text: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_async_text(&self, span: DetectSpan, text: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_reference(&self, span: DetectSpan, r#ref: ReferenceInsert, tail: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_command(&self, span: DetectSpan, claim: CommandClaim, tail: String, merge_history: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_file_references(&self, references: Vec<ReferenceInsert>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_quote(&self, text: String, labels: QuoteNodeLabels, summary: Option<QuoteSummary>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_quote(&self, key: NodeKey) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn delete_adjacent_quote(&self, event: KeyboardEvent, backward: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear_committed_draft(&self, prefix_length: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn restore_draft(&self, draft: String, occurrences: Vec<DraftReference>, quotes: Vec<DraftQuote>, labels: QuoteNodeLabels) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn keep_undo_baseline(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear_history(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/editor/span-map.ts
pub fn resolve_point(layout: ComposerLayout, offset: f64) -> Option<ResolvedPoint> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/span-map.ts
pub fn select_span(layout: ComposerLayout, span: DetectSpan) -> Option<RangeSelection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/span-map.ts
pub fn select_detect_span(span: DetectSpan) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/span-map.ts
pub fn replace_detect_span_with_text(span: DetectSpan, text: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/span-map.ts
pub fn replace_detect_span_with_nodes(span: DetectSpan, nodes: Vec<LexicalNode>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/text-ref.ts
impl TextRefNode {
    pub fn get_type() -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clone(node: TextRefNode) -> TextRefNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn import_json(json: SerializedTextRefNode) -> TextRefNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn export_json(&self) -> SerializedTextRefNode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_dom(&self, config: EditorConfig) -> HTMLElement {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_text_entity(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn can_insert_text_before(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/editor/text-ref.ts
pub fn grow_text_ref(node: TextNode, get_match: TextRefMatch) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/text-ref.ts
pub fn register_text_ref_decoration(editor: LexicalEditor, lexicon_of: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/text-ref.ts
pub fn rescan_text_refs(editor: LexicalEditor) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
pub fn install_draft_keyboard_dismissal(editor: LexicalEditor, destination: RefObject<HTMLElement>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
pub fn reveal_draft_selection(scroll_ref: RefObject<HTMLDivElement>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
pub fn focus_draft_editor(editor: LexicalEditor, reveal_selection: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
pub fn install_draft_wheel(scroll_ref: RefObject<HTMLDivElement>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
pub fn install_draft_file_picker(keyboard: ComposerKeyboard, gate: MutableRefObject<Pick<DraftViewGate, String>>, file_input_ref: RefObject<HTMLInputElement>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
pub fn install_draft_keymap(editor: LexicalEditor, keyboard: ComposerKeyboard, gate: MutableRefObject<DraftViewGate>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/editor/view-binding.ts
pub fn keep_draft_focus(event: MouseEvent<HTMLButtonElement>, editor: Option<LexicalEditor>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
pub fn guard_of(phase: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
pub fn frozen(phase: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
pub fn same_summary(left: Option<QuoteSummary>, right: Option<QuoteSummary>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
pub fn projection_content_changed(prev: EditorProjection, next: EditorProjection) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
pub fn error_text(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
pub fn loaded_prompts(entries: Vec<SessionEventLikeEntry>) -> Vec<LoadedPrompt> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/facade.ts
impl SessionInputShell {
    pub fn editor(&self) -> LexicalEditor {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn projection(&self) -> EditorProjection {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(deps: SessionInputDeps) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_editor_update(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_draft(&self, text: DraftInput) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_quote(&self, text: String, summary: Option<QuoteSummary>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_lexicon_subscription(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn restore_command(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_command_restore(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn draft_snapshot(&self) -> DraftSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn persist_current_draft(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request_draft_initialization(&self, options: DraftInitializationOptions) -> DraftInitializationResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn draft_initialization_blocked(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn session_accepts_insertion(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn add_attachments(&self, ids: Vec<DraftAttachmentId>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn add_files(&self, references: Vec<ReferenceInsert>, ids: Vec<DraftAttachmentId>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn add_references(&self, references: Vec<ReferenceInsert>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn can_insert_references(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_attachment(&self, id: DraftAttachmentId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prune_attachments(&self, available: Vec<DraftAttachmentId>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn paste(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn submit(&self, mode: InputSubmitMode, source: Option<String>, allow_empty: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn arbitrate(&self, key: ArbitrateKey, composing: bool) -> ArbitrateOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn steer_queue(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn space(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn recall_history(&self, direction: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss_popup(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn caret_span(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_command(&self, claim: CommandClaim, span: TokenSpan) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_claim(&self, claim: CommandClaim, span: TokenSpan, merge_history: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_reference(&self, r#ref: ReferenceInsert, span: TokenSpan) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn consume_token(&self, guard: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_text(&self, text: String, span: TokenSpan, keep_completing: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify(&self, level: String, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn focus(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> Vec<DraftAttachmentId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> InputState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind_draft_persistence(&self, write: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind_file_picker(&self, picker: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn can_pick_files(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pick_files(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch_run(&self, ev: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run(&self, effects: Vec<InputEffect>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn execute(&self, fx: InputEffect) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn commit_draft(&self, retain_suffix_of: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sink_serialized(&self, attempt: SubmitAttempt, draft: String, mode: InputSubmitMode) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify_submission(&self, submission: Option<MessageSubmission>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle_sink(&self, attempt: SubmitAttempt, pending: SubmitOutcome) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accept_sink(&self, attempt: SubmitAttempt) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_sink_outcome(&self, attempt: SubmitAttempt, outcome: SubmitOutcome) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail_sink(&self, attempt: SubmitAttempt, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adjudicate(&self, attempt: SubmitAttempt, draft: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_submit(&self, attempt: SubmitAttempt, claim: CommandClaim, args: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dead(&self, attempt: SubmitAttempt) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn compose(&self) -> InputState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/file-intake.ts
pub fn clipboard_files(transfer: DataTransfer) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/file-intake.ts
pub fn create_composer_file_intake() -> ComposerFileIntake {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/hub.ts
pub fn draft_needs_hold(input: InputState, session: SessionSnapshot) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/hub.ts
pub fn write_unload_marks(session_ids: Vec<SessionId>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/hub.ts
pub fn take_unload_mark(session_id: SessionId) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/hub.ts
impl InputHub {
    pub fn new(root_ctx: Context, t: TranslateNS<String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn r#for(&self, actx: Context) -> SessionInput {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request_draft_initialization(&self, binding: SessionBinding, options: DraftInitializationOptions) -> DraftInitializationResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn shell_for(&self, binding: SessionBinding) -> SessionInputShell {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn hold_draft(&self, binding: SessionBinding, shell: SessionInputShell) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn draft_held_sessions(&self) -> Vec<SessionId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn shell(&self, id: SessionId) -> SessionInputShell {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn keyboard(&self, id: SessionId) -> ComposerKeyboard {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retry(&self, id: SessionId, failure_seq: SessionSeq) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn can_pick_files(&self, id: SessionId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pick_files(&self, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn input_triggers(&self, id: SessionId) -> Option<InputTriggerController> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sink(&self, session: SessionFace, text: String, attachment_ids: Vec<DraftAttachmentId>, mode: InputSubmitMode, signal: AbortSignal, accept: serde_json::Value) -> SubmitOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn steer_queue(&self, session: SessionFace, shell: SessionInputShell) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn controller(&self, actx: Context) -> Option<InputTriggerController> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn popup(&self, actx: Context) -> Option<PopupDismissFace> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sessions(&self) -> ISessions {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn conversation(&self) -> ConversationAttachmentFace {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/machine.ts
pub fn unreachable(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/machine.ts
pub fn args_after(draft: String, token: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/machine.ts
impl SubmitMachine {
    pub fn state(&self) -> SubmitSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sending_attempt(&self) -> Option<SubmitAttempt> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch(&self, ev: InputEvent) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn follow_command(&self, command: Option<CommandClaim>) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_attempt(&self, mode: InputSubmitMode, draft: String, occurrences: Vec<Occurrence>, quotes: Vec<DraftQuote>, attachment_ids: Vec<DraftAttachmentId>, submission: Option<MessageSubmission>) -> SubmitAttempt {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn send(&self, attempt: SubmitAttempt) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_enter(&self, ev: Extract<InputEvent, serde_json::Value>) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_adjudicated(&self, attempt: SubmitAttempt, outcome: serde_json::Value) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_adjudication_failed(&self, attempt: SubmitAttempt, message: String) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_submit_settled(&self, ev: Extract<InputEvent, serde_json::Value>) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_sink_settled(&self, ev: Extract<InputEvent, serde_json::Value>) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_release(&self) -> Vec<InputEffect> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/input/prompt.ts
pub fn push_text(tokens: Vec<DraftToken>, text: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/prompt.ts
pub fn normalize_quote_boundaries(tokens: Vec<DraftToken>) -> Vec<DraftToken> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/prompt.ts
pub fn serialize_draft_prompt(draft: DraftSnapshot, serialize_reference: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/submission-analytics.ts
pub fn analytics_preset(id: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/submission-analytics.ts
pub fn report_message_submission(ctx: Context, submission: MessageSubmission) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/submission-policy.ts
pub fn resolve_submit_mode(preferred: BusyEnterBehavior, running: bool, gesture: ComposerSubmitGesture, steering_available: bool) -> InputSubmitMode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/input/submission-policy.ts
impl ComposerSubmissionPolicy {
    pub fn new(host: Option<ConfigForm<ConversationSettings>>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_busy_enter(&self, behavior: BusyEnterBehavior) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adopt(&self, host: ConfigForm<ConversationSettings>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
pub fn text_of(content: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
pub fn queue_attachments(content: serde_json::Value) -> Vec<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
pub fn queue_file(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
pub fn queue_thumb(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
pub fn queue_dock(arg_0: QueueDockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/queue/QueueDock.tsx
pub fn queue_dock_entry_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/service.ts
pub fn browser_draft_attachment(file: File) -> ComposerImageAttachment {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/service.ts
pub fn probe_dimensions(attachment: ComposerImageAttachment) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/service.ts
pub fn next_paint() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/service.ts
pub fn base64_image_of(file: File) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/service.ts
impl UnsupportedImageMediaTypeError {
    pub fn new(media_type: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/service.ts
impl ConversationController {
    pub fn new(ctx: Context, config: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn send(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn send_session(&self, session: SessionFace, text: String, attachment_ids: Vec<DraftAttachmentId>, mode: InputSubmitMode, signal: Option<AbortSignal>, accept: Option<serde_json::Value>) -> SubmitOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_drafts(&self, session_id: SessionId, files: Vec<File>, upload_images: bool) -> Vec<ComposerAttachment> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retry_file_upload(&self, session_id: SessionId, id: DraftAttachmentId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebind_draft_files(&self, session_id: SessionId, ids: Vec<DraftAttachmentId>, upload_images: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_file_upload(&self, session_id: SessionId, attachment: ComposerAttachment) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pump_file_uploads(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_draft_attachments(&self, ids: Vec<DraftAttachmentId>) -> Vec<ComposerAttachment> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn serialize_draft_attachments(&self, attachment_ids: Vec<DraftAttachmentId>) -> DraftAttachmentSerializationResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_draft_attachment(&self, id: DraftAttachmentId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn drop_upload(&self, id: DraftAttachmentId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn forget_upload(&self, id: DraftAttachmentId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_draft_attachments(&self, attachments: Vec<ComposerAttachment>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn update_queue(&self, item_id: MessageId, action: QueueAction) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn cancel(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn load_older(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scoped_session(&self, op: String) -> SessionFace {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scope_id(&self, op: String) -> SessionId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn require_sessions(&self) -> ISessions {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle_submitted_attachments(&self, session_id: SessionId, attachments: Vec<ComposerAttachment>, retirement: Extract<PendingSubmissionRetirement, serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn encode_image(&self, file: File) -> Omit<Extract<SubmitAttachment, serde_json::Value>, String> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/service.ts
pub fn image_media_type(value: String) -> ImageMediaType {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/service.ts
pub fn is_image_media_type(value: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/service.ts
pub fn revoke_preview(url: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx
pub fn enter_behavior_row(arg_0: EnterBehaviorRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx
pub fn format_tokens(value: f64, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx
pub fn context_meter(arg_0: ContextMeterProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx
pub fn conversation_session_view(arg_0: ConversationViewsProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx
pub fn no_conversation_width_controls() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx
pub fn conversation_content(props: ConversationContentProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationHeader.tsx
pub fn conversation_header(arg_0: ConversationHeaderProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx
pub fn conversation_main_panel(props: ConversationSlotProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationPanel.tsx
pub fn conversation_panel(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationRoot.tsx
pub fn conversation_root(props: ConversationRootProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub fn views_more_menu(arg_0: ViewsMoreMenuProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub fn label_needs_tooltip(label: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub fn view_tab_label(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub fn derive_ancestry(list: SessionListState, id: SessionId) -> Vec<Breadcrumb> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub fn equal_breadcrumbs(left: Vec<Breadcrumb>, right: Vec<Breadcrumb>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub fn conversation_session_header(arg_0: ConversationSessionHeaderProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx
pub fn conversation_session(props: ConversationSessionProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx
pub fn read_width_preference() -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx
pub fn resolve_content_width(column_width: f64, preference: Option<f64>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx
pub fn width_per_pixel(body: HTMLElement) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx
pub fn wheel_delta_y(event: React::WheelEvent, scrollport: HTMLElement) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx
pub fn width_handle(props: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/ConversationWidthControls.tsx
pub fn conversation_width_controls(arg_0: ConversationWidthControlsProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx
pub fn default_conversation_views(arg_0: ConversationSessionSlotProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx
pub fn workspace_label(cwd: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx
pub fn workspace_chip(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx
pub fn hero_fish(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/EmptyHero.tsx
pub fn hero_shell(arg_0: HeroShellProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub fn status_dot_state(status: serde_json::Value) -> StateDotState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub fn status_label(status: serde_json::Value, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub fn progress_label(todos: Vec<TodoItem>, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub fn todo_panel(arg_0: TodoPanelProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub fn todo_dock(arg_0: TodoDockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/TodoPanel.tsx
pub fn todo_dock_entry_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/control-row-layout.ts
pub fn observe_control_row(row: HTMLElement) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/safari.ts
pub fn is_safari_browser(identity: BrowserIdentity) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/skeleton/safari.ts
pub fn repair_safari_textarea_layout(input: Option<HTMLTextAreaElement>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/stop-sequence.ts
impl StopSequence {
    pub fn new(interval_ms: serde_json::Value, release: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn press(&self, target: StopTarget) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-conversation/src/client/stop-shortcut.ts
pub fn install_stop_shortcut(shortcuts: Shortcuts, sessions: ISessions, open_turn: serde_json::Value, ui_session: UiSession, cancel: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/stores.ts
pub fn create_conversation_store() -> EngineStoreHandle<ConversationStoreState, ConversationActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/stores.ts
pub fn read_conversation_draft(session_id: SessionId) -> DraftSnapshot {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/stores.ts
pub fn read_conversation_view_preference(session_id: SessionId) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/user-text/UserText.tsx
pub fn user_text(arg_0: FactoryComponentPropsOf<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/user-text/UserText.tsx
pub fn plain_user_text(arg_0: UserTextNodeProps<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/user-text/UserText.tsx
pub fn session_reference(arg_0: UserTextNodeProps<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/user-text/session-reference-rule.ts
pub fn session_reference_rule_match(text: serde_json::Value, from: serde_json::Value, context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/user-text/whitespace-rules.ts
pub fn replacement(text: String, start: f64, end: f64, display: String) -> UserTextNode<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/user-text/whitespace-rules.ts
pub fn collapse_whitespace_rule_match(text: serde_json::Value, from: serde_json::Value, context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/user-text/whitespace-rules.ts
pub fn trim_whitespace_rule_match(text: serde_json::Value, from: serde_json::Value, context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/view-pins.ts
pub fn create_view_pins() -> ViewPins {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/client/view-selection.ts
pub fn resolve_active_view(tabs: Vec<ViewTab>, selected_id: Option<String>) -> Option<ViewTab> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-conversation/src/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/FeedbackDialog.tsx
pub fn feedback_dialog(arg_0: FeedbackDialogProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/MessageFeedbackActions.tsx
pub fn message_feedback_actions(props: MessageFeedbackActionProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/MessageFeedbackActions.tsx
pub fn feedback_rating_buttons(arg_0: MessageFeedbackActionProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
pub fn describe(code: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
pub fn fail(code: String) -> MessageFeedbackActionFailure {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
pub fn carrier_failure(error: serde_json::Value) -> MessageFeedbackActionFailure {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/controller.ts
impl MessageFeedbackController {
    pub fn new(remote: serde_json::Value, session_id: SessionId) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ensure(&self) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resync(&self) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rate(&self, message_id: MessageId, rating: MessageFeedbackRating, entry: FeedbackRecord) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retract(&self, message_id: MessageId, rating: MessageFeedbackRating) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn put_committed(&self, message_id: MessageId, rating: MessageFeedbackRating, entry: FeedbackRecord, observed: Option<MessageFeedbackItem>) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn delete_committed(&self, message_id: MessageId, observed: MessageFeedbackItem) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn load(&self) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mutate(&self, operation: serde_json::Value, options: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn commit(&self, message_id: MessageId, item: Option<MessageFeedbackItem>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, view: MessageFeedbackView) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-message-feedback/src/client/dialog.ts
impl FeedbackDialogController {
    pub fn new(submit: FeedbackSubmit) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open(&self, target: FeedbackDialogTarget) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn edit(&self, draft: Partial<Pick<FeedbackDialogState, String>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn submit_draft(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss_failure(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn acknowledge(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss_toast(&self, seq: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-message-feedback/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-message-feedback/src/client/surface.ts
impl FeedbackSurface {
    pub fn new(ctx: ClientContext, session_id: SessionId) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn record_session(&self, entry: FeedbackRecord) -> MessageFeedbackActionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-message-feedback/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/app.tsx
pub fn build_render_app(deps: AssemblyDeps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bind.ts
pub fn bind_snapshot_selector<T>(w: HostObservable<T>) -> SnapshotSelectorHook<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn use_host() -> SlotRendererHost {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn use_root_binding() -> StandardSourceBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn use_scope_binding() -> StandardSourceBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn scope_binding_provider(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn observable_hook<T>(source: HostObservable<T>) -> SnapshotSelectorHook<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn absent_source_get_snapshot() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn absent_source_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn maybe_observable_hook<T>(source: Option<HostObservable<T>>) -> MaybeSnapshotSelectorHook<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn use_absent_snapshot<S>(selector: serde_json::Value, equal: Option<serde_json::Value>) -> Option<S> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn keyed_hook_call(default_key: Option<String>, key_or_selector: serde_json::Value, second: serde_json::Value, equal: serde_json::Value) -> KeyedHookCall {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn keyed_observable_hook(source: Option<KeyedStandardSource>, default_key: Option<String>) -> KeyedSnapshotHook {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn identity(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn absent_keyed_hook(key_or_selector: serde_json::Value, second: serde_json::Value, equal: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn root_standard_provider(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/bindings.tsx
pub fn scope_provider(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/errors.ts
impl SlotAssemblyError {

}


// source: packages/client/ui-renderer/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/registry.ts
pub fn entry_name(ctx: Context) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/registry.ts
impl SlotRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inject(&self, key: serde_json::Value, callback: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn install(&self, renderer: SlotRenderer) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn install_locale(&self, face: LocaleFace) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn provide_root(&self, contribution: RootStandardSourceContribution) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn install_scope(&self, scope: Exclude<SlotScope, String>, adapter: SlotScopeAdapter) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind_store_scope(&self, binding: Pick<ScopedStandardSourceBinding, String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render_slot(&self, key: K, owner: OwnerOf<K>) -> ReturnType<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries(&self, key: serde_json::Value) -> Vec<StoredEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries_of_slot(&self, key: serde_json::Value) -> Vec<StoredEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, root: Option<String>) -> Vec<LiveCompositionNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_entry_error(&self, r#fn: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spec(&self, key: K) -> Option<SlotSpec<serde_json::Value>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn subscribe(&self, key: serde_json::Value, r#fn: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_version(&self, key: serde_json::Value) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, options: ErasedRegisterOptions, component: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_factory(&self, options: ErasedFactoryOptions, component: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn host_face(&self) -> SlotRendererHost {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_root_binding(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_scope_revision(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_store(&self, handle: EngineStoreHandle, scope_binding: Option<ScopedStandardSourceBinding>) -> StoreInstanceLike {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_factory_store(&self, definition: StoredFactory, scope_binding: Option<ScopedStandardSourceBinding>, occurrence: serde_json::Value) -> Option<StoreInstanceLike> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retain_factory_occurrence(&self, definition: StoredFactory, occurrence: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_store_scope(&self, key: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn acquire(&self, handle: EngineStoreHandle, scope: SlotScope) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, handle: EngineStoreHandle) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/client/registry.ts
pub fn copy_unique<T>(kind: String, target: std::collections::HashMap<String, T>, values: Option<Readonly<std::collections::HashMap<String, T>>>, final_props: std::collections::HashSet<String>, prop_name_of: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/registry.ts
pub fn require_scope_key(definition: StoredFactory, binding: Option<ScopedStandardSourceBinding>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/renderer.ts
pub fn boot_handoff(props: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/renderer.ts
pub fn mount_app(container: HTMLElement, app: serde_json::Value) -> Root {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/renderer.ts
impl UiRenderer {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mount(&self, container: HTMLElement) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn unmount(&self, mounted: RendererMount) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn bound_render_factory_slot(caller: FactoryRenderOwner) -> RenderFactorySlot {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn bound_render_slot(host: SlotRendererHost, entry: StoredEntry) -> RenderSlotBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn bound_render_slot_chain(host: SlotRendererHost, entry: StoredEntry) -> RenderSlotChainBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn bound_factory_render_slot(host: SlotRendererHost, definition: StoredFactory) -> RenderSlotBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn bound_factory_render_slot_chain(host: SlotRendererHost, definition: StoredFactory) -> RenderSlotChainBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn run_inject(entry: Pick<StoredEntry, String>, binding: Option<StandardSourceBinding>, actions: Option<serde_json::Value>) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn bind_inject_sources(face: InjectedProps) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn cached_slot_inject(face: Option<serde_json::Value>) -> BoundSlotInject {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn bind_slot_hook_factories(factories: SlotHookFactories, standard: InjectedProps, hook_context: serde_json::Value) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn cached_root_inject(entry: StoredEntry, actions: Option<serde_json::Value>) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn cached_session_inject(entry: StoredEntry, binding: StandardSourceBinding, actions: Option<serde_json::Value>) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn cached_session_maybe_inject(entry: StoredEntry, binding: StandardSourceBinding, actions: Option<serde_json::Value>) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn locale_seat(face: LocaleFace, ns: String) -> Translate {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn noop_subscribe() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn zero_revision() -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn locale_subscription(face: LocaleFace) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn use_locale_revision(face: Option<LocaleFace>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn entry_key_of(entry: StoredEntry) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn session_generation_key_of(binding: ScopedStandardSourceBinding) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
impl HocContentError {
    pub fn new(original: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
impl HocContentBoundary {
    pub fn get_derived_state_from_error(error: serde_json::Value) -> Never {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self) -> ReactNode {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
impl HocOutletBoundary {
    pub fn get_derived_state_from_error(error: serde_json::Value) -> Never {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self) -> ReactNode {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
impl SlotErrorBoundary {
    pub fn get_derived_state_from_error(error: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn component_did_catch(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self) -> ReactNode {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
impl FactoryErrorBoundary {
    pub fn get_derived_state_from_error(error: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn component_did_catch(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self) -> ReactNode {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn materialize_standard_binding(binding: StandardSourceBinding, optional: bool, default_key: Option<String>) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn standard_props(scope: SlotScope, root_binding: StandardSourceBinding, scope_binding: Option<StandardSourceBinding>) -> InjectedProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn scope_area_provider(adapter: SlotScopeAdapter) -> SessionProviderComponent {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn standard_kit(host: SlotRendererHost, entry: StoredEntry, scope: SlotScope, root_binding: StandardSourceBinding, scope_binding: Option<StandardSourceBinding>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn contextual_entry(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn render_entry(slot_key: String, comp: FC<InjectedProps>, kit: InjectedProps, standard: InjectedProps, injected: InjectedProps, slot_injected: BoundSlotInject, owner_props: serde_json::Value, hook_context: serde_json::Value, has_hook_context: bool, children: Option<ReactNode>) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn session_entry(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn session_maybe_entry_body(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn session_maybe_entry(arg_0: EntryProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn use_maybe_incarnation(binding: StandardSourceBinding) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn root_entry(arg_0: EntryProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn use_factory_slot_runtime(name: String, fallback: FC<InjectedProps>) -> FC<InjectedProps> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn assert_no_prop_overlap(owner: String, provided: InjectedProps, received: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn factory_kit(host: SlotRendererHost, definition: StoredFactory, root_binding: StandardSourceBinding, scope_binding: Option<StandardSourceBinding>, occurrence: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn factory_occurrence(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn factory_occurrence_body(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn factory_outlet(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn strict_session_entry(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn render_hoc_content(owner: serde_json::Value, children: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn hoc_layer(host: SlotRendererHost, slot_key: String, spec: SlotSpec<SlotEntryDef>, entry: StoredEntry, render_inner: RenderHocInner) -> FC<HocLayerProps> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn hoc_layers_for(winners: Vec<StoredEntry>, entry_key: Option<String>) -> Vec<StoredEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn compose_hoc_layers(host: SlotRendererHost, slot_key: String, spec: SlotSpec<SlotEntryDef>, layers: Vec<StoredEntry>) -> RenderHocInner {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn same_layers(a: Vec<StoredEntry>, b: Vec<StoredEntry>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn hoc_chain_for(host: SlotRendererHost, slot_key: String, spec: SlotSpec<SlotEntryDef>, entry_key: Option<String>) -> RenderHocInner {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn hoc_outlet(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn slot_outlet(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn render_outlet_content(host: SlotRendererHost, slot_key: String, owner_props: serde_json::Value, opts: Option<OutletOpts>, scope_binding: StandardSourceBinding, spec: SlotSpec<SlotEntryDef>) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn render_chain_result(slot_key: String, elected: ReactNode, opts: Option<serde_json::Value>, anchor: SlotAnchorTag) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn root_outlet(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/scoped-slots.tsx
pub fn create_slot_renderer() -> SlotRenderer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/styles/document-styles.ts
pub fn style_key(owner: String, path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-renderer/src/client/styles/document-styles.ts
impl DocumentStyles {
    pub fn new(container: HTMLElement, modules: Pick<ClientModuleLoader, String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mount(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn styles_of(&self, record: ClientModuleRecord) -> ModuleStyles {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collect_styles(&self) -> std::collections::HashMap<String, RequestedStyle> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-renderer/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/EnvironmentSection.tsx
pub fn environment_section(arg_0: EnvironmentSectionProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/PanelDetails.tsx
pub fn panel_details(arg_0: FactoryComponentPropsOf<String>) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/PanelFold.tsx
pub fn panel_fold(arg_0: FactoryComponentPropsOf<String>) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/ProjectRow.tsx
pub fn project_row(arg_0: ProjectRowProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
pub fn use_overlay_dismissal(panel: serde_json::Value, open: bool, toggle_id: String, close: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
pub fn use_focus_return(hidden: bool, toggle_id: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
pub fn section_half(event: DragEvent<HTMLElement>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
pub fn can_reorder(head: Element) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
pub fn motion_after(motion: PanelMotion, presentation: serde_json::Value, fits: bool) -> PanelMotion {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
pub fn use_section_reorder(move_section: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanel.tsx
pub fn session_panel(arg_0: SessionPanelProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/SessionPanelToggle.tsx
pub fn session_panel_toggle(arg_0: SessionPanelToggleProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/element-ids.ts
pub fn panel_element_id(session_id: SessionId) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/element-ids.ts
pub fn toggle_element_id(session_id: SessionId) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/sections.ts
pub fn project_sections(entries: Vec<StoredEntry>, report: serde_json::Value) -> Vec<SessionPanelSectionEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/sections.ts
pub fn order_sections(sections: Vec<SessionPanelSectionEntry>, preferred: Vec<String>) -> Vec<SessionPanelSectionEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/sections.ts
pub fn section_source(ctx: ClientContext) -> SectionSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/visibility.ts
pub fn presentation_of(fits: bool, visibility: SessionPanelVisibility, session_id: SessionId) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-panel/src/client/visibility.ts
impl SessionPanelState {
    pub fn create_probe_ref(&self, session_id: SessionId, probe: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn toggle(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_overlay(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop_following(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_overlay(&self, session_id: Option<SessionId>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn attach(&self, session_id: SessionId, probe: String, element: HTMLElement) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn report(&self, session_id: SessionId, probe: String, dockable: Option<bool>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-session-panel/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
impl<T> PendingInteractionDomain<T> {
    pub fn new(precedence: serde_json::Value, changed: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn values_snapshot(&self) -> Vec<T> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, interaction: T, delegate: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self) -> Vec<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-session/src/client/index.ts
impl UiSession {
    pub fn new(ctx: Context, sessions: ISessions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn binding_source(&self, reference: Option<SessionReference>) -> HostObservable<StandardSourceBinding> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn when_access(&self, session_id: SessionId, action: RemoteEndpoint, callback: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn provide(&self, descriptor: SessionSourceDescriptor<Hooks, KeyedHooks, Props>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_pending_interaction(&self, precedence: serde_json::Value) -> PendingInteractionPublisher<T> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_bindings(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source_for(&self, owner: SessionBinding) -> BindingSource {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_main(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn watch_main_retention(&self, session_id: Option<SessionId>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_pending_interactions(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_materialized_binding(&self, owner: SessionBinding) -> MaterializedBinding {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn materialize(&self, binding: SessionBinding) -> ScopedStandardSourceBinding {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn materialize_absent(&self) -> StandardSourceBinding {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-session/src/client/index.ts
pub fn create_binding_source(value: StandardSourceBinding) -> BindingSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
pub fn validate_contribution(descriptor: RuntimeSessionSourceDescriptor, contribution: RuntimeSessionSourceContribution) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
pub fn reject_undeclared(kind: String, declared: Option<Vec<String>>, values: Option<Readonly<std::collections::HashMap<String, serde_json::Value>>>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
pub fn copy_declared<T>(kind: StandardMemberKind, target: std::collections::HashMap<String, T>, declared: Option<Vec<String>>, values: Option<Readonly<std::collections::HashMap<String, T>>>, final_props: std::collections::HashSet<String>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
pub fn declare_absent(kind: StandardMemberKind, target: std::collections::HashMap<String, ()>, declared: Option<Vec<String>>, final_props: std::collections::HashSet<String>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
pub fn claim_standard_prop(kind: StandardMemberKind, name: String, final_props: std::collections::HashSet<String>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/index.ts
pub fn same_pending_interactions(left: std::collections::HashMap<SessionId, SessionPendingInteractionBase>, right: std::collections::HashMap<SessionId, SessionPendingInteractionBase>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/client/session-provider.tsx
pub fn render_session_area(binding: StandardSourceBinding, arg_1: SessionAreaProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/PlanReviewPanel.tsx
pub fn tooltip(description: Option<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/PlanReviewPanel.tsx
pub fn plan_review_panel(arg_0: PlanReviewPanelProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub fn parse_recommended_label(label: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub fn recommended_options(question: serde_json::Value) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub fn is_question_draft_progress(value: serde_json::Value, question_count: f64) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub fn is_composing(event: KeyboardEvent<HTMLTextAreaElement>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub fn answer_field(props: AnswerFieldProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub fn question_composer(props: QuestionComposerProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionComposer.tsx
pub fn question_flow(arg_0: QuestionFlowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/QuestionReplyView.tsx
pub fn question_reply_bubble(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub fn settle_pending_composer(settle: serde_json::Value, failure_message: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub fn plan_review_of(questions: Vec<QuestionItem>) -> Option<PlanReview> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub fn question_error(code: QuestionRejectionCode) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
pub fn create_waterfall_request(deadline: Option<f64>, signal: Option<AbortSignal>, on_settle: serde_json::Value) -> QuestionWaterfallRequest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/contract/slots.ts
impl PendingQuestion {
    pub fn new(session_id: SessionId, questions: Vec<AskUserQuestionItem>, call_id: Option<ToolCallId>, siblings: Option<Vec<serde_json::Value>>, review: Option<Vec<AskUserQuestionAnswerItem>>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn key_of(session_id: SessionId, call_id: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn live_keys(&self) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_snapshot(&self) -> QuestionCardSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reschedule(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn tick(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn attach_waterfall(&self, channel: QuestionWaterfallChannel) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn detach_waterfall(&self, channel: QuestionWaterfallChannel) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn has_waterfall(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn attach_rpc(&self, channel: QuestionRpcChannel) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn attach_seat(&self, seat: QuestionSeat) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_state(&self, state: UserQuestionState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn take_time(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn hold_focus(&self, now: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_focus(&self, now: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn engage(&self, now: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn timeout(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn delegate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn answer(&self, answer: QuestionAnswer) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-user-questions/src/client/draft-store.ts
pub fn create_question_draft_store() -> EngineStoreHandle<QuestionDraftState, QuestionDraftActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/index.ts
impl QuestionCards {
    pub fn new(publish: PendingInteractionPublisher<PendingQuestion>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn by_call_id(&self, session_id: SessionId, call_id: String) -> Option<QuestionCard> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source(&self, key: String) -> Option<PendingQuestion> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn values(&self) -> Vec<QuestionCard> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn keys_for(&self, session_id: SessionId) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ensure(&self, session_id: SessionId, questions: Vec<AskUserQuestionItem>, call_id: Option<ToolCallId>) -> QuestionCard {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(&self, pending: PendingQuestion) -> QuestionCard {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reveal(&self, session_id: SessionId, call_id: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn review(&self, session_id: SessionId, call_id: String, record: UserQuestionRecord) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-user-questions/src/client/index.ts
pub async fn answer_question(ctx: ClientContext, owner: ClientContext, request: ClientQuestionRequest, next: ClientQuestionNext, cards: QuestionCards) -> ClientQuestionAnswer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/index.ts
pub fn publish_continued_questions(ctx: ClientContext, cards: QuestionCards) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn is_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn reply_pairs_of(text: String) -> Pick<QuestionReplyData, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn reply_answer_values(data: QuestionReplyData, id: String) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn reply_clipboard_text(data: QuestionReplyData, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn reply_source(event: Pick<SessionEvent<String>, String>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn json_record(text: String) -> Option<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn call_questions(value: serde_json::Value) -> Option<Vec<QuestionReplyQuestion>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn result_reply(questions: Vec<QuestionReplyQuestion>, event: SessionEvent<String>) -> Option<QuestionReplyState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn answered_question_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn answered_question_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn answered_question_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn answered_question_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn question_reply_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn question_reply_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn question_reply_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/client/question-reply.ts
pub fn question_reply_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-user-questions/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/computer-use/computer-use/src/brand.ts
pub fn computer_use_provider_name(name: String) -> ComputerUseProviderName {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/computer-use/computer-use/src/index.ts
impl ComputerUseRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn provider_name(&self) -> Option<ComputerUseProviderName> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, name: ComputerUseProviderName) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn is_enoent(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn is_eexist(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn is_enotdir(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn is_abort_error(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn error_message(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn is_permission_error(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn throw_if_aborted(signal: Option<AbortSignal>, verb: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn read_file_abortable(absolute_path: String, display_path: String, verb: String, signal: Option<AbortSignal>) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn version_of(info: BigIntStats) -> FsVersion {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn expand_home_prefix(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn local_display_path(cwd: String, path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn resolve_local_target(cwd: String, path: String) -> LocalTarget {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn path_type(info: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn path_link_type(info: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn probe_stats<T>(absolute_path: String, read_stats: serde_json::Value) -> Option<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn probe(absolute_path: String) -> Option<PathInfo> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn probe_no_follow(absolute_path: String) -> Option<PathLinkInfo> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn resolve_listed_child_target(parent: LocalTarget, name: String) -> LocalTarget {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn list_directory(target: LocalTarget, signal: Option<AbortSignal>) -> Vec<LocalDirEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn not_text_error(verb: String, display_path: String) -> FsError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn decode_utf8(buffer: Uint8Array, verb: String, display_path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn decode_utf8_stream(decoder: TextDecoder, chunk: Option<Uint8Array>, verb: String, display_path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn stat_regular_file(target: LocalTarget, verb: String, signal: Option<AbortSignal>) -> Stats {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn read_whole_text(target: LocalTarget, signal: Option<AbortSignal>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn read_whole_bytes(target: LocalTarget, signal: Option<AbortSignal>, max_bytes: f64, internals: FsIoInternals) -> Uint8Array {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn read_byte_window(target: LocalTarget, range: serde_json::Value, signal: Option<AbortSignal>) -> Uint8Array {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn stream_whole_text(target: LocalTarget, signal: Option<AbortSignal>) -> AsyncIterable<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn remove_staging_dir_or_throw(staging_dir: String, original_error: serde_json::Value, remove_staging_dir: serde_json::Value) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn throw_guarded_create_failure(error: serde_json::Value, absolute_path: String, display_path: String, inspect_publication_target: serde_json::Value) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn write_io_error(path: String, error: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn write_file_atomic(absolute_path: String, content: String, mode: Option<f64>, signal: Option<AbortSignal>, internals: FsIoInternals, options: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn remove_file(absolute_path: String, display_path: String, internals: FsIoInternals) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn normalize_line_endings(content: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn detect_line_endings(raw: String) -> LineEndings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn restore_line_endings(content: String, line_endings: LineEndings) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn count_occurrences(content: String, needle: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn read_for_edit(absolute_path: String, display_path: String, signal: Option<AbortSignal>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub async fn read_text_for_diff(absolute_path: String, max_bytes: f64, signal: Option<AbortSignal>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/fsio.ts
pub fn apply_literal_edit(content: String, old_string: String, new_string: String, replace_all: bool, display_path: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/index.ts
impl LocalFileSystem {
    pub async fn watch(&self, target: FsTarget, changed: serde_json::Value, signal: AbortSignal) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn with_lock(&self, target_key: String, op: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn with_locks(&self, keys: Vec<String>, op: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve(&self, path: String, opts: Option<serde_json::Value>) -> FsTarget {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process_path(&self, target: FsTarget) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process_path_from_host_path(&self, host_path: String) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn file_url(&self, target: FsTarget) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn contains(&self, parent: FsTarget, child: FsTarget) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stat(&self, target: FsTarget, signal: Option<AbortSignal>) -> Option<FsInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn lstat(&self, path: String, opts: Option<serde_json::Value>, signal: Option<AbortSignal>) -> Option<FsPathInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_text(&self, target: FsTarget, signal: Option<AbortSignal>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stream_text(&self, target: FsTarget, signal: Option<AbortSignal>) -> AsyncIterable<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_bytes(&self, target: FsTarget, signal: Option<AbortSignal>, max_bytes: f64) -> Uint8Array {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_byte_range(&self, target: FsTarget, range: serde_json::Value, signal: Option<AbortSignal>) -> Uint8Array {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list_dir(&self, target: FsTarget, signal: Option<AbortSignal>) -> Vec<FsDirEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write_text(&self, target: FsTarget, content: String, expected: Option<FsWriteIntent>, signal: Option<AbortSignal>) -> FsWriteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn edit_text(&self, target: FsTarget, edit: FsEditRequest, expected: Option<serde_json::Value>, signal: Option<AbortSignal>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn patch_text(&self, target: FsTarget, hunks: Vec<PatchHunk>, expected: Option<serde_json::Value>, signal: Option<AbortSignal>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn delete_file(&self, target: FsTarget, expected: Option<serde_json::Value>, signal: Option<AbortSignal>) -> FsDeleteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn move_file(&self, source: FsTarget, destination: FsTarget, options: serde_json::Value, signal: Option<AbortSignal>) -> FsMoveOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write_target(&self, target: FsTarget, expected: Option<FsWriteIntent>) -> Option<PathInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn require_file(&self, target: FsTarget, expected: Option<serde_json::Value>, verb: String) -> PathInfo {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn patch_content(&self, target: FsTarget, before: String, hunks: Vec<PatchHunk>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn version_after_write(&self, after: Option<serde_json::Value>, target: FsTarget) -> FsVersion {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/fs-local/src/win32.ts
pub async fn win32() -> Win32Bindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/win32.ts
pub fn errno_code(win32_code: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/win32.ts
pub fn win32_error(syscall: String, win32_code: f64, path: String) -> Win32ErrnoException {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/win32.ts
pub async fn read_file_dacl_win32(path: String) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/win32.ts
pub async fn copy_file_dacl_win32(source: String, destination: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-local/src/win32.ts
pub async fn replace_file_win32(replaced: String, replacement: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-observation-policy/src/index.ts
impl ObservedStateGate {
    pub fn owner(&self, actor: Option<serde_json::Value>) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get(&self, owner: serde_json::Value, target_key: String) -> Option<FsObservation> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set(&self, owner: serde_json::Value, target_key: String, observation: FsObservation) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn write_intent(&self, target: FsTarget, actor: Option<serde_json::Value>) -> FsWriteIntent {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn edit_intent(&self, target: FsTarget, actor: Option<serde_json::Value>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn delete_intent(&self, target: FsTarget, actor: Option<serde_json::Value>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn require_present(&self, target: FsTarget, actor: Option<serde_json::Value>, verb: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn observe(&self, target: FsTarget, observation: FsObservation, actor: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/fs-observation-policy/src/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/apply.ts
pub fn trim_whitespace(value: String, leading: bool) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/apply.ts
pub fn normalize_punctuation(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/apply.ts
pub fn seek_sequence(lines: Vec<String>, pattern: Vec<String>, start: f64, eof: bool) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/apply.ts
pub fn apply_hunks(before: String, hunks: Vec<PatchHunk>) -> ApplyHunksResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
impl PatchParseError {
    pub fn new(line_number: f64, reason: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn trim(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn trim_end(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn patch_lines(patch: String) -> Vec<InputLine> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn empty_hunk(hunk: PatchHunk) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn ensure_update(operation: Option<PatchOperation>, line_number: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn new_hunk(line_number: f64) -> PatchHunk {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn read_update(operation: Extract<PatchOperation, serde_json::Value>, line: InputLine) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-patch/src/parse.ts
pub fn parse_patch(patch: String) -> Vec<PatchOperation> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-sandbox/src/containment.ts
pub fn is_missing(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-sandbox/src/containment.ts
pub fn comparable_path(path: String, case_sensitive: bool) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-sandbox/src/containment.ts
pub fn is_lexically_under(path: String, root: String, case_sensitive: bool) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-sandbox/src/containment.ts
pub async fn stat_if_present(path: String) -> Option<BigIntStats> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-sandbox/src/containment.ts
pub fn same_identity(left: BigIntStats, right: BigIntStats) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-sandbox/src/containment.ts
pub async fn is_path_under(path: String, root: String, case_sensitive: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs-sandbox/src/index.ts
impl SandboxedFileSystem {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sandbox_mode(&self) -> SandboxMode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write_text(&self, target: FsTarget, content: String, expected: Option<FsWriteIntent>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsWriteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn edit_text(&self, target: FsTarget, edit: FsEditRequest, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn patch_text(&self, target: FsTarget, hunks: serde_json::Value, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn delete_file(&self, target: FsTarget, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsDeleteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn move_file(&self, source: FsTarget, destination: FsTarget, options: serde_json::Value, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsMoveOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn checked_target(&self, target: FsTarget, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsTarget {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/fs/src/errno.ts
pub fn fs_error_from_errno(operation: String, display_path: String, error: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs/src/index.ts
impl FileSystem {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn watch(&self, target: FsTarget, changed: serde_json::Value, signal: AbortSignal) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sandbox_mode(&self) -> Option<SandboxMode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, path: String, opts: Option<serde_json::Value>) -> FsTarget {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process_path(&self, target: FsTarget) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process_path_from_host_path(&self, host_path: String) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn file_url(&self, target: FsTarget) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn contains(&self, parent: FsTarget, child: FsTarget) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stat(&self, target: FsTarget, signal: Option<AbortSignal>) -> Option<FsInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn lstat(&self, path: String, opts: Option<serde_json::Value>, signal: Option<AbortSignal>) -> Option<FsPathInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_text(&self, target: FsTarget, signal: Option<AbortSignal>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stream_text(&self, target: FsTarget, signal: Option<AbortSignal>) -> AsyncIterable<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_bytes(&self, target: FsTarget, signal: Option<AbortSignal>, max_bytes: f64) -> Uint8Array {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_byte_range(&self, target: FsTarget, range: serde_json::Value, signal: Option<AbortSignal>) -> Uint8Array {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list_dir(&self, target: FsTarget, signal: Option<AbortSignal>) -> Vec<FsDirEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn write_text(&self, target: FsTarget, content: String, expected: Option<FsWriteIntent>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsWriteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn edit_text(&self, target: FsTarget, edit: FsEditRequest, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn patch_text(&self, target: FsTarget, hunks: Vec<PatchHunk>, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn delete_file(&self, target: FsTarget, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsDeleteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn move_file(&self, source: FsTarget, destination: FsTarget, options: serde_json::Value, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsMoveOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/fs/src/types.ts
pub fn fs_target_key(key: String) -> FsTargetKey {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs/src/types.ts
pub fn fs_version(v: String) -> FsVersion {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/fs/src/types.ts
impl FsError {
    pub fn new(message: String, code: FsErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/tool-fs-search/src/direct-call.ts
pub fn accepted_direct_call_value(ctx: Context, tool: ToolDefinition, exec: ToolExecution, result: ToolExecutionResult, decision: PostToolDecision) -> Option<JsonValue> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn parse_glob_args(args: serde_json::Value) -> GlobInput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn build_glob_command(input: GlobInput) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn relative_to_search_root(path: String, root: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn strip_leading_separators(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn top_level_segment(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn sample_across_top_level(paths: Vec<String>, max_items: f64, root: serde_json::Value) -> GlobSample {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn format_glob_output(sample: GlobSample, seen: f64, spill_ref: Option<SpillRef>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn format_glob_page(items: Vec<String>, seen: f64, spill_ref: Option<SpillRef>, basis: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn render_glob_paths(paths: Vec<String>, caps: GlobToolCaps, root: String, spill_ref: Option<SpillRef>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn glob_card_page(paths: Vec<String>, caps: GlobToolCaps, root: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn present_glob_call(args: serde_json::Value) -> GenericCallView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn present_glob_result(args: serde_json::Value, result: ToolResult) -> Option<SearchResultView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/glob.ts
pub fn apply_glob_tool(ctx: Context, caps: GlobToolCaps) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn validate_include(include: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn parse_grep_args(args: serde_json::Value) -> GrepInput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn build_grep_command(input: GrepInput) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn malformed_record(detail: String, cause: Option<serde_json::Value>) -> SearchError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn parse_record(line: String) -> Option<GrepMatch> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn parse_grep_matches(stdout: String) -> Vec<GrepMatch> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn match_noun(count: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn format_grep_matches(matches: Vec<GrepMatch>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn format_grep_output(retained: RetainedItems<GrepMatch>, spill_ref: Option<SpillRef>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn format_retained_grep(retained: RetainedItems<GrepMatch>, spill_ref: Option<SpillRef>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn present_grep_call(args: serde_json::Value) -> GenericCallView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn present_grep_result(args: serde_json::Value, result: ToolResult) -> Option<SearchResultView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/grep.ts
pub fn apply_grep_tool(ctx: Context, caps: GrepToolCaps) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/index.ts
pub fn assert_positive_integer(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/index.ts
pub async fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn group_matches_by_file(matches: Vec<GrepMatch>) -> Vec<MetaFileMatches> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn meta_bytes(meta: SearchMeta) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn cap_meta_bytes(meta: SearchMeta, max_meta_bytes: f64) -> SearchMeta {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn grep_search_meta(retained: RetainedPage<GrepMatch>, max_meta_bytes: f64) -> SearchMeta {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn detach_text(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn glob_search_meta(retained: RetainedPage<String>, max_meta_bytes: f64) -> SearchMeta {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn is_search_line_match(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn is_search_file_matches(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/presentation.ts
pub fn search_view_from_meta(meta: serde_json::Value) -> Option<SearchResultView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
impl SearchError {
    pub fn new(message: String, code: SearchErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub fn stderr_excerpt(stderr_text: String, truncated: bool) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub fn classify_run_failure(tool_name: String, exit_code: f64, stderr_text: String, stderr_truncated: bool) -> SearchError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub fn complete_stdout(tool_name: String, stdout: SubprocessOutputRead, raw_output_max_bytes: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub async fn run_ripgrep(ctx: Context, exec: ToolExecution, tool_name: String, argv: Vec<String>, raw_output_max_bytes: f64, grace_ms: f64, stderr_max_bytes: f64) -> RipgrepRun {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub fn to_workdir_relative(path: String, workdir: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub fn preview_line(line: String, max_bytes: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub fn retain_grep_matches(matches: Vec<GrepMatch>, max_matches: f64, max_line_bytes: f64) -> RetainedItems<GrepMatch> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub fn retain_glob_paths(paths: Vec<String>, max_results: f64) -> RetainedItems<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs-search/src/search-core.ts
pub async fn try_save_formatted_result(ctx: Context, exec: ToolExecution, suggested_name: String, content: String) -> Option<SpillRef> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
impl PatchToolError {

}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub fn rejection(code: PatchFailureCode, message: String) -> HarnessError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub fn refusal_error(first: PatchRefusal, rest: Vec<PatchRefusal>) -> HarnessError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub fn patch_tool_value(report: PatchExecutionReport) -> PatchToolValue {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub fn patch_stopped(value: PatchToolValue) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub fn completed_lines(operations: serde_json::Value) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub fn render_patch(value: PatchToolValue) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-output.ts
pub fn patch_presentation_meta(value: PatchToolValue) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-presentation.ts
pub fn present_patch_call(patch: String) -> Option<DiffCallView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch-presentation.ts
pub fn present_patch_result(result: ToolResult) -> Option<DiffResultView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/apply-patch.ts
pub fn apply_apply_patch_tool(ctx: Context, sandbox: FsSandboxController) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/diff.ts
pub fn compute_hunk_diffs(path: String, before: String, after: String) -> Vec<FileDiff> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/diff.ts
pub fn is_file_diff(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/diff.ts
pub fn diffs_from_meta(meta: serde_json::Value) -> Option<Vec<FileDiff>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/diff.ts
pub fn stopped_from_meta(meta: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/diff.ts
pub fn path_from_meta(meta: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/edit.ts
pub fn parse_edit_args(args: serde_json::Value) -> EditInput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/edit.ts
pub fn format_edit_output(display_path: String, replace_all: bool) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/edit.ts
pub fn apply_edit_tool(ctx: Context, sandbox: FsSandboxController) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/error.ts
pub fn remediate_fs_error(error: FsError, display_path: String) -> FsError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/error.ts
pub fn remediate_fs_error(error: serde_json::Value, display_path: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/error.ts
pub fn remediate_fs_error(error: serde_json::Value, display_path: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/image-error.ts
impl ImageInputError {
    pub fn new(message: String, code: ImageInputErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/tool-fs/src/index.ts
pub fn assert_positive_integer(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/mutation-result.ts
pub fn mutation_result<T>(ctx: Context, target: FsTarget, outcome: T, exec: ToolExecution) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/execute.ts
pub async fn unchanged(ctx: Context, before: Vec<BeforeTarget>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/execute.ts
pub async fn commit_patch(ctx: Context, sandbox: FsSandboxController, exec: ToolExecution, policy: Option<SandboxExecutionPolicy>, operations: Vec<PlannedOperation>) -> PatchExecutionReport {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/index.ts
pub async fn execute_patch(ctx: Context, sandbox: FsSandboxController, exec: ToolExecution, request: PatchExecutionRequest) -> PatchExecutionReport {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/plan.ts
pub async fn plan_patch(ctx: Context, sandbox: FsSandboxController, exec: ToolExecution, request: PatchExecutionRequest) -> PatchPlan {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/plan.ts
pub fn source_intent(ctx: Context, exec: ToolExecution, target: FsTarget, kind: String) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/plan.ts
pub fn destination_intent(ctx: Context, exec: ToolExecution, target: FsTarget) -> Option<FsWriteIntent> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/plan.ts
pub fn patch_failure(sandbox: FsSandboxController, policy: Option<SandboxExecutionPolicy>, error: FsError, path: String) -> PatchFailure {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/plan.ts
pub fn mutation_targets(operation: PlannedOperation) -> Vec<FsTarget> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/patch/preflight.ts
impl Preflight {
    pub fn new(ctx: Context, sandbox: FsSandboxController, exec: ToolExecution, policy: Option<SandboxExecutionPolicy>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn state(&self, target: FsTarget) -> SimulatedFile {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn regular(&self, state: SimulatedFile, target: FsTarget) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn source(&self, state: SimulatedFile, target: FsTarget, kind: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn destination(&self, state: SimulatedFile, target: FsTarget) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn content(&self, state: SimulatedFile, target: FsTarget) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, target: FsTarget, content: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn check(&self, operation: PlannedOperation) -> Option<PatchFailure> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn simulate(&self, operation: PlannedOperation) -> Option<PatchFailure> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/tool-fs/src/patch/preflight.ts
pub async fn preflight_patch(ctx: Context, sandbox: FsSandboxController, exec: ToolExecution, policy: Option<SandboxExecutionPolicy>, operations: Vec<PlannedOperation>) -> Vec<PatchRefusal> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn matches_bytes(data: Uint8Array, offset: f64, expected: Vec<f64>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn matches_ascii(data: Uint8Array, offset: f64, value: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn sniff_image_media_type(data: Uint8Array) -> Option<ImageMediaType> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn image_media_type_for_path(file_path: String) -> Option<ImageMediaType> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub async fn assert_image_capable_route(ctx: Context, exec: ToolExecution, requested_path: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn assert_deployment_accepts(attachments: AttachmentStore, media_type: ImageMediaType, display_path: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn image_ref_from_value(image: serde_json::Value) -> ImageAttachmentRef {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn format_image_read_output(display_path: String, image: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn image_read_content(value: ImageReadValue) -> Vec<ContentBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn save_failure(error: serde_json::Value, attachments: AttachmentStore, facts: SaveFailureFacts) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn save_failure_detail(error: AttachmentError, attachments: AttachmentStore, facts: SaveFailureFacts) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-image.ts
pub fn apply_read_image_tool(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn new_accumulator() -> WindowAccumulator {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn truncate_line(line: String, max_line_length: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn line_byte_size(line: String, current_line_count: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn wants_next_line(acc: WindowAccumulator, request: ReadWindow) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn consume_line(acc: WindowAccumulator, raw_line: String, request: ReadWindow) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn strip_carriage_return(line: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn finish(acc: WindowAccumulator, request: ReadWindow, display_path: String) -> WindowResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub async fn build_window(chunks: serde_json::Value, request: ReadWindow, display_path: String) -> WindowResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn format_read_output(display_path: String, outcome: FileReadOutcome) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn is_file_text_line(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-render.ts
pub fn read_meta_from_meta(meta: serde_json::Value) -> Option<FsReadMeta> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read-target.ts
pub async fn resolve_regular_read_target(ctx: Context, exec: ToolExecution, requested_path: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read.ts
pub fn parse_positive_integer(value: f64, name: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read.ts
pub fn parse_read_args(args: serde_json::Value, max_limit: f64) -> ReadInput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/read.ts
pub fn apply_read_tool(ctx: Context, caps: ReadToolCaps) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/sandbox.ts
impl FsSandboxController {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schema_fields(&self) -> EscalationSchemaFields {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_policy(&self, tool_name: String, args: FsEscalationArgs, exec: ToolExecution) -> Option<SandboxExecutionPolicy> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn map_error(&self, error: FsError, policy: Option<SandboxExecutionPolicy>) -> FsError {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn map_error(&self, error: serde_json::Value, policy: Option<SandboxExecutionPolicy>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn map_error(&self, error: serde_json::Value, policy: Option<SandboxExecutionPolicy>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/tool-fs/src/session-cwd.ts
pub async fn session_resolve_options(ctx: Context, exec: ToolExecution) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/write.ts
pub fn parse_write_args(args: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/write.ts
pub fn format_write_output(display_path: String, outcome: Pick<FsWriteOutcome, String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-fs/src/write.ts
pub fn apply_write_tool(ctx: Context, sandbox: FsSandboxController) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn maybe_truncate(content: String, max_output_chars: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn codepoint_compare(left: String, right: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn match_offsets(content: String, search: String) -> Vec<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn line_numbers_at(content: String, offsets: Vec<f64>) -> Vec<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
impl MutationPolicy {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, exec: ToolRunContext) -> Option<SandboxExecutionPolicy> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn map_error(&self, error: serde_json::Value, policy: Option<SandboxExecutionPolicy>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub async fn resolve_target(ctx: Context, path: String, signal: AbortSignal) -> FsTarget {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub async fn stat_existing(ctx: Context, target: FsTarget, command: String, exec: ToolRunContext) -> FsInfo {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn required_for_command(value: Option<String>, parameter: String, command: String, allow_empty: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn format_file_view(path: String, content: String, max_output_chars: f64, view_range: Option<Vec<f64>>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub async fn list_directory(ctx: Context, target: FsTarget, max_output_chars: f64, exec: ToolRunContext) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub async fn view_path(ctx: Context, path: String, view_range: Option<Vec<f64>>, max_output_chars: f64, exec: ToolRunContext) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub async fn create_file(ctx: Context, policy: MutationPolicy, path: String, file_text: Option<String>, exec: ToolRunContext) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub async fn replace_in_file(ctx: Context, policy: MutationPolicy, path: String, old_str: Option<String>, new_str: Option<String>, exec: ToolRunContext) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub async fn insert_in_file(ctx: Context, policy: MutationPolicy, path: String, insert_line: Option<f64>, new_str: Option<String>, exec: ToolRunContext) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn present_editor_call(args: serde_json::Value) -> ToolCallView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn register_str_replace_editor(ctx: Context, config: ResolvedConfig) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/fs/tool-str-replace-editor/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/abort.ts
pub fn abort_error(signal: AbortSignal) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/abort.ts
pub fn throw_if_aborted(signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/abort.ts
pub fn abortable<T>(work: T, signal: Option<AbortSignal>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/connection.ts
pub fn write_connection_message(stdin: serde_json::Value, message: serde_json::Value, done: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/connection.ts
impl LspConnection {
    pub fn new(spec: ConnectionSpec, spawner: ConnectionSpawner, on_server_request: serde_json::Value, writer: ConnectionWriter) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stderr_tail(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn failed(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn failed_with(&self, error: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settled_failure(&self, error: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request(&self, method: String, params: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify(&self, method: String, params: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel(&self, request_id: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn peek_next_id(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_managed_range_exit(&self, signal: Option<AbortSignal>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_stdout(&self, chunk: Buffer) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch(&self, message: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn handle_server_request(&self, id: serde_json::Value, method: String, params: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn handle_response(&self, id: f64, frame: std::collections::HashMap<String, serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn write(&self, message: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn exit_message(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stdin_failure(&self, error: Error) -> Error {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail(&self, error: Error) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail_all(&self, error: Error) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/lsp/lsp-stdio/src/connection.ts
pub fn spawn_failure(error: serde_json::Value) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/connection.ts
pub fn response_error(method: String, error: std::collections::HashMap<String, serde_json::Value>) -> LspError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/connection.ts
pub fn as_error(value: serde_json::Value) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/framing.ts
pub fn encode_message(message: serde_json::Value) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/framing.ts
impl MessageDecoder {
    pub fn new(max_message_bytes: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn push(&self, chunk: Buffer) -> Vec<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn next(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/lsp/lsp-stdio/src/framing.ts
pub fn parse_content_length(header_text: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/framing.ts
pub fn protocol_error(message: String, options: Option<ErrorOptions>) -> LspError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/host.ts
pub async fn canonicalize_workspace(fs: FileSystem, workspace_root: String, signal: Option<AbortSignal>) -> HostWorkspace {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/host.ts
pub async fn read_host_source(fs: FileSystem, file_path: String, workspace: HostWorkspace, max_document_bytes: f64, signal: Option<AbortSignal>) -> HostSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/host.ts
pub fn rethrow_with_fs_context(error: serde_json::Value, context: String) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub fn throw_teardown_failures(results: Vec<PromiseSettledResult<()>>, message: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
impl LspQueryTeardownError {
    pub fn new(query: HarnessError, teardown: serde_json::Value, cause: AggregateError) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub fn query_and_teardown_failure(query: serde_json::Value, teardown: serde_json::Value) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub fn message_of(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub async fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub fn validate_server_config(provider_id: String, resolved: ResolvedServerConfig) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub fn assert_timer(provider_id: String, name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
pub fn assert_positive_integer(provider_id: String, name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/index.ts
impl LocalLspProvider {
    pub fn new(provider_id: String, fs: serde_json::Value, config: ResolvedServerConfig, executable: String, spawner: ConnectionSpawner) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_disposed(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_active(&self, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn query_signal(&self, signal: Option<AbortSignal>) -> AbortSignal {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn query(&self, request: LspProviderQuery, signal: Option<AbortSignal>) -> LspQueryResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enqueue(&self, workspace: WorkspaceKey, signal: Option<AbortSignal>, run: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn instance_for(&self, workspace_key: WorkspaceKey, workspace: HostWorkspace) -> LspInstance {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn evict_if_current(&self, workspace: WorkspaceKey, instance: LspInstance) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_instance(&self, workspace: HostWorkspace) -> LspInstance {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose_all(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/lsp/lsp-stdio/src/instance.ts
impl LspInstance {
    pub fn new(spec: InstanceSpec, spawner: ConnectionSpawner, writer: Option<ConnectionWriter>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dead(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_transport_failure(&self, error: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn query(&self, request: LspProviderQuery, source: HostSource, signal: Option<AbortSignal>) -> LspQueryResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn initialize(&self) -> WireServerCapabilities {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run_query(&self, request: LspProviderQuery, source: HostSource, signal: Option<AbortSignal>) -> LspQueryResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn send_request(&self, operation: LspOperation, uri: String, position: serde_json::Value, signal: Option<AbortSignal>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn race_abort(&self, send: serde_json::Value, request_id: f64, signal: AbortSignal) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn normalize(&self, operation: LspOperation, payload: serde_json::Value) -> LspQueryResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn answer_server_request(&self, method: String, params: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start_teardown(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn await_teardown_attempt(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn tear_down(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn graceful_shutdown(&self, signal: AbortSignal) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn force_terminate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/lsp/lsp-stdio/src/instance.ts
pub fn mark_settled() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn request_method(operation: LspOperation) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn capability_value(capabilities: WireServerCapabilities, operation: LspOperation) -> WireProviderCapability {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn supports_capability(value: WireProviderCapability) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn supports_operation(capabilities: WireServerCapabilities, operation: LspOperation) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn supports_transient_open(sync: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn is_open_close_kind(kind: WireTextDocumentSyncKind) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn negotiate_position_encoding(encoding: Option<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn initialize_capabilities(result: serde_json::Value) -> WireServerCapabilities {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn to_range(range: WireRange) -> LspRange {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn is_location_link(value: std::collections::HashMap<String, serde_json::Value>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn is_location(value: std::collections::HashMap<String, serde_json::Value>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn is_range(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn is_position(value: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn is_protocol_coordinate(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn normalize_locations(payload: serde_json::Value) -> Vec<LspLocation> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn render_marked_string(value: WireMarkedString) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn normalize_hover(payload: serde_json::Value) -> Option<LspHover> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn render_hover_contents(contents: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn is_marked_string(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp-stdio/src/translate.ts
pub fn malformed_response(message: String) -> LspError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp/src/brand.ts
pub fn lsp_provider_id(id: String) -> LspProviderId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp/src/index.ts
impl LspError {
    pub fn new(message: String, code: String, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/lsp/lsp/src/index.ts
pub fn final_extension(file_path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/lsp/src/index.ts
impl Lsp {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_provider(&self, provider: LspProvider) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn query(&self, request: LspQueryRequest, signal: Option<AbortSignal>) -> LspQueryResult {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/lsp/lsp/src/index.ts
pub fn normalize_extension(ext: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/index.ts
pub fn assert_positive_integer(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/index.ts
pub fn assert_timer(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn parse_lsp_args(args: LspToolArgs) -> LspToolInput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn is_operation(value: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn one_based(value: f64, name: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn format_locations(locations: Vec<LspLocation>, workspace_uri: String, max_locations: f64, max_result_chars: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn format_hover(hover: Option<LspHover>, max_result_chars: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn bound_result(text: String, max_chars: f64, label: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn render_uri(uri: String, workspace_uri: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn file_path(url: URL, windows: bool) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/lsp/tool-lsp/src/render.ts
pub fn present_lsp_call(args: LspToolArgs) -> GenericCallView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/account.ts
pub fn is_running(phase: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/account.ts
pub fn operation_id(id: String) -> ConnectorOperationId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/account.ts
impl ServerAccount {
    pub fn new(ctx: Context, server: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> McpAccountView {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn observe(&self, listener: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self, kind: McpAccountKind) -> ConnectorOperationId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn cancel(&self, id: ConnectorOperationId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn finish(&self, kind: Exclude<McpAccountKind, String>) -> ConnectorOperationId {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-account/src/account.ts
pub fn connecting(status: McpAccountKey, detail: LocalizedText, buttons: Vec<ConnectorAccountButton>) -> ConnectorAccountDisplay {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/account.ts
pub fn unavailable(retryable: bool, failure: Pick<ConnectorAccountDisplay, String>) -> ConnectorAccountDisplay {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/account.ts
pub fn reconnect_detail(reason: Exclude<McpAuthorizationReason, String>, copy: McpAccountCopy) -> LocalizedText {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/account.ts
pub fn present(view: McpAccountView, copy: McpAccountCopy) -> ConnectorAccountDisplay {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/account.ts
pub fn section_copy(copy: McpAccountCopy) -> ConnectorAccountCopy {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-account/src/index.ts
impl McpAccounts {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, registration: McpAccountRegistration) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-account/src/locales.ts
pub fn text(key: McpAccountKey) -> LocalizedText {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/config.ts
pub fn has_oauth_with_authorization_header(config: Config) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/connection.ts
pub fn resolve_reconnect_policy(config: Option<ReconnectConfig>, path: String) -> ResolvedReconnectPolicy {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/connection.ts
pub fn start_connection(ctx: Context, config: Config, policy: ResolvedReconnectPolicy, status: McpStatusCell, oauth: Option<McpOAuthCredentials>) -> ConnectionHandle {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/credentials.ts
pub fn templated_fields(config: Config) -> Vec<(serde_json::Value, serde_json::Value)> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/credentials.ts
impl<T> McpTemplateBinding<T> {
    pub fn new(ctx: Context, config: T) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remember(&self, value: V) -> V {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn redacting(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn redact(&self, text: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn diagnostic(&self, error: serde_json::Value, operation: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve(&self, signal: AbortSignal) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/deadline.ts
pub fn with_deadline<T>(promise: T, remaining_ms: f64, timeout_message: String) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
impl McpLocalError {
    pub fn new(message: String, code: McpLocalErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
impl McpToolError {
    pub fn new(message: String, code: McpToolErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
pub fn mcp_request_error(error: serde_json::Value, operation: String, redact: Option<serde_json::Value>) -> HarnessError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
impl McpAuthorizationRequired {
    pub fn new(reason: McpAuthorizationReason) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
pub fn oauth_failure(error: serde_json::Value) -> Option<McpAuthorizationRequired> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
pub fn redact_secrets(text: String, secrets: Iterable<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
pub fn segment_of(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/diagnostic.ts
pub fn describe_error(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/generation.ts
impl McpGeneration {
    pub fn new(client: Client, close_timeout_ms: f64, diagnostic: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn connect(&self, config: Config, timeout_ms: Option<f64>, fetch: Option<FetchLike>, auth_provider: Option<Required<AuthProvider>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_open(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run(&self, operation: serde_json::Value, timeout_ms: Option<f64>) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self, reason: Error) -> McpCloseResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn finish(&self, reason: Error) -> McpCloseResult {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/host.ts
impl McpClientHost {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn validate(&self, input: ConfigInput, path: Vec<String>) -> Config {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mount(&self, config: Config) -> McpServerInstance {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn probe(&self, config: Config, options: Option<McpProbeOptions>) -> McpProbeResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn authorization(&self, config: serde_json::Value, changed: serde_json::Value) -> McpOAuthAuthorization {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/index.ts
pub async fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/oauth-credentials.ts
pub fn oauth_record(payload: serde_json::Value) -> CredentialRecord {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/oauth-credentials.ts
pub fn safe_oauth_error(error: serde_json::Value) -> McpLocalError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/oauth-credentials.ts
pub fn assert_oauth_url(value: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/oauth-credentials.ts
pub fn oauth_fetch(signal: AbortSignal, timeout_ms: f64) -> FetchLike {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/oauth-credentials.ts
impl McpOAuthCredentials {
    pub fn new(ctx: Context, config: McpOAuthConfig) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn store(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn client_key(&self, server_url: String, issuer: String, redirect_uri: String) -> CredentialKey {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn client(&self, key: CredentialKey, issuer: String) -> Option<StoredOAuthClientInformation> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn save_client(&self, key: CredentialKey, issuer: String, information: StoredOAuthClientInformation, signal: AbortSignal) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn invalidate_client(&self, key: CredentialKey) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn parse(&self, record: Option<CredentialRecord>, server_url: String) -> McpOAuthGrant {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self, server_url: String, signal: AbortSignal) -> McpOAuthGrant {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn refresh(&self, bound: McpOAuthGrant, token: String, signal: AbortSignal) -> McpOAuthGrant {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn transport(&self, bound: McpOAuthGrant, signal: AbortSignal, send: FetchLike) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/oauth.ts
pub fn callback_page(lines: Vec<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/oauth.ts
impl McpOAuthAuthorization {
    pub fn new(ctx: Context, config: serde_json::Value, changed: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current(&self) -> Option<McpOAuthAttemptView> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self) -> McpOAuthAttemptView {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retire(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn cancel(&self, id: McpOAuthAttemptId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> McpCloseResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update(&self, attempt: Attempt, view: Omit<McpOAuthAttemptView, String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn safe_failure(&self, error: serde_json::Value) -> McpLocalError {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run(&self, attempt: Attempt, session: AuthorizationSession, web_server: WebServer) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/probe.ts
pub fn resolve_probe_options(options: McpProbeOptions) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/probe.ts
pub async fn probe_server(ctx: Context, config: Config, options: McpProbeOptions) -> McpProbeResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/server-context.ts
pub fn register_server_context(ctx: Context, server: String, connection: ServerContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/status.ts
impl McpStatusCell {
    pub fn closure(&self) -> McpCloseResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn opened(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn record_closure(&self, result: McpCloseResult) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn detach(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(warn: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_warning_sink(&self, warn: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current(&self) -> McpConnectionStatus {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_change(&self, callback: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update(&self, next: McpConnectionStatus) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/status.ts
pub fn register_status_cell(fiber: Fiber, warn: serde_json::Value) -> McpStatusCell {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/status.ts
pub fn connection_status_in(fiber: Fiber) -> Option<McpConnectionStatusHandle> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/templates.ts
impl MissingTemplateValue {
    pub fn new(message: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/templates.ts
pub fn credential_refs_in(value: String) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/templates.ts
pub fn assert_template_syntax(value: String, r#where: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/templates.ts
pub async fn resolve_template_string(value: String, r#where: String, credential: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tool-loading.ts
impl McpToolLoader {
    pub fn new(ctx: Context, server_name: String, description_max_length: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn size(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, tools: std::collections::HashMap<String, ToolDefinition>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn catalog(&self, scope: Option<ScopeKey>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn summary(&self, description: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn load(&self, requested: Vec<String>, agent: Option<Agent>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, loads: AgentLoads, name: String, definition: ToolDefinition) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/tools.ts
impl McpToolRegistrationError {
    pub fn new(message: String, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn public_tool_name(server_name: String, raw_name: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub async fn sync_tools(client: Client, ctx: Context, opts: ToolBridgeOptions, previous: ToolDisposers, eligible: serde_json::Value) -> ToolDisposers {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn compile_output_check(validators: AjvJsonSchemaValidator, tool: Tool) -> Option<OutputCheck> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn supported_output_schema(candidate: serde_json::Value) -> Option<JsonSchemaNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn create_mcp_tool_definition(ctx: Context, options: McpToolDefinitionOptions) -> ToolDefinition {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn create_output(raw_name: String, structured_schema: Option<JsonSchemaNode>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn create_executor(ctx: Context, options: McpToolDefinitionOptions, projections: WeakMap<ToolExecution, PreparedProjection>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn contains_image(content: Vec<JsonValue>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn is_record(value: JsonValue) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn is_image_media_type(value: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn decode_image(block: ImageContent) -> SaveImageAttachment {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub async fn resolve_image_admission(ctx: Context, exec: ToolExecution) -> AttachmentStore {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn image_diagnostic(block: McpContentBlock, reason: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub async fn prepare_image_projection(ctx: Context, exec: ToolExecution, content: Vec<JsonValue>, tool_name: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn extract_text(mcp_content: Vec<JsonValue>, tool_name: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/tools.ts
pub fn project_content(mcp_content: Vec<JsonValue>, tool_name: String, image: serde_json::Value) -> Vec<ContentBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/transport.ts
pub fn build_child_env(extra: std::collections::HashMap<String, String>) -> std::collections::HashMap<String, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-client/src/transport.ts
pub fn create_transport(config: Config, fetch: Option<FetchLike>, auth_provider: Option<AuthProvider>) -> Transport {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-manager/src/index.ts
impl McpServerManager {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn service_init(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self) -> Vec<McpManagedServerView> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, name: String, entry: McpServerRegistration) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn watch(&self, signal: AbortSignal) -> AsyncIterable<Vec<McpManagedServerView>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn restart(&self, name: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn probe_from_client(&self, name: String, signal: AbortSignal) -> McpProbeResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn probe(&self, name: String, options: Option<McpProbeOptions>) -> McpProbeResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start_authorization(&self, name: String) -> McpOAuthAttemptView {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn cancel_authorization(&self, name: String, id: McpOAuthAttemptId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn sign_out(&self, name: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn authorization_for(&self, name: String) -> McpOAuthAuthorization {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn record_for(&self, name: String) -> ManagedRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retire(&self, record: ManagedRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries(&self) -> Readonly<std::collections::HashMap<String, ResolvedEntry>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries_changed(&self, what: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn changed(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schedule(&self, op: serde_json::Value, what: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enqueue(&self, op: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn reconcile_once(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn remount(&self, name: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mount(&self, name: String, entry: ResolvedEntry, existing: Option<ManagedRecord>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn unmount(&self, name: String, record: ManagedRecord) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close_record(&self, name: String, record: ManagedRecord) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retain_cleanup_failure(&self, record: ManagedRecord, result: McpCloseResult) -> McpCloseResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_status(&self, name: String, status: McpManagedServerStatus) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current_status(&self, name: String, entries: serde_json::Value) -> McpManagedServerStatus {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify_status(&self, name: String, status: McpManagedServerStatus) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn validate_entries(&self, entries: Readonly<std::collections::HashMap<String, ResolvedEntry>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn client_config(&self, name: String, entry: ResolvedEntry) -> McpClientConfig {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-resources/src/index.ts
impl ResourceLayer {
    pub fn is_empty(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-resources/src/index.ts
impl McpResourceRuntime {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, server: String, provider: McpResourceProvider) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_tools(&self, scope: Option<ScopeKey>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request(&self, server: String, request: McpResourceRequest, exec: ToolExecution) -> JsonValue {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/mcp/mcp-resources/src/render.ts
pub fn render_resource_result(server: String, value: JsonValue) -> Vec<ContentBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-resources/src/tools.ts
pub fn output_render(args: serde_json::Value, value: JsonValue) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/mcp/mcp-resources/src/tools.ts
pub fn register_resource_tools(ctx: Context, request: RequestResource) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bindings.ts
pub fn validate_bindings(request: PtcRunRequest, program_format: PtcProgramFormat) -> std::collections::HashMap<String, PtcBindingNamespace> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bindings.ts
pub async fn invoke_binding(binding: Option<PtcBindingFunction>, args: PtcJsonValue, image: Option<serde_json::Value>) -> BindingResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn matches_inspection(value: serde_json::Value, snapshot: PtcJsonValue, images: Pick<WeakMap<serde_json::Value, String>, String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn define_binding_error_field(error: Error, key: String, value: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
impl LogBuffer {
    pub fn new(max_bytes: f64, sink: serde_json::Value, on_limit: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn push(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn discard(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn overflowed(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn make_inspect(logs: Pick<LogBuffer, String>, images: Pick<WeakMap<serde_json::Value, String>, String>, emit_image: serde_json::Value, inspections: Option<Pick<WeakMap<serde_json::Value, BindingInspection>, String>>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn capture_stream_writes(logs: Pick<LogBuffer, String>, stream: PatchableStream) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn prepare_completion(value: serde_json::Value, available_bytes: f64, max_output_bytes: f64) -> ProgramResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn prepare_failure(kind: String, message: String, available_bytes: f64) -> ProgramResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn prepare_exception(error: serde_json::Value, available_bytes: f64) -> ProgramResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn make_binding_error_class(descriptor: serde_json::Value) -> BindingErrorConstructor {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn binding_failure(error_class: Option<BindingErrorConstructor>, member_name: String, message: String) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/bootstrap.ts
pub fn make_namespaces(data: Pick<ProgramBootData, String>, host: Pick<HostMethods, String>, error_classes: Pick<std::collections::HashMap<String, BindingErrorConstructor>, String>, inspections: Pick<WeakMap<serde_json::Value, BindingInspection>, String>, decode_image: Option<serde_json::Value>, is_image: Option<serde_json::Value>) -> Vec<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/config.ts
pub fn resolve_repl_scoped(config: Pick<Config, String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/config.ts
pub fn validate_config(config: ResolvedConfig) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/configuration.ts
pub fn resolve_persistent_execution(program_format: PtcProgramFormat) -> Pick<Required<Config>, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/environment.ts
pub fn without_runtime_warning(emit_warning: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/environment.ts
pub fn filter_runtime_warnings(state: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/environment.ts
pub fn quiet_runtime_call<T>(call: serde_json::Value) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/environment.ts
pub fn clear_program_environment(state: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/async-function.ts
pub fn create_async_function_evaluator(options: ProgramEvaluatorOptions) -> ProgramEvaluator {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/index.ts
pub fn create_program_evaluator(format: PtcProgramFormat, report_error: serde_json::Value, import_handler: Option<ProgramImportHandler>) -> ProgramEvaluator {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/repl.ts
pub fn create_repl_evaluator(options: ProgramEvaluatorOptions) -> ProgramEvaluator {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl-evaluator.ts
pub fn create_scoped_repl_evaluator(options: ScopedReplEvaluatorOptions) -> ProgramEvaluator {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl-evaluator.ts
pub fn describe_thrown(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl-evaluator.ts
pub fn report_redeclarations(redeclarations: Vec<ScopedReplRedeclaration>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub fn scan_program(code: String, options: serde_json::Value) -> ScopedReplScan {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub fn build_program_source(code: String, scan: ScopedReplScan, carried: Vec<ScopedReplBinding>, options: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
impl ScopedReplScopes {
    pub fn new(options: ScopedReplScopesOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn compile(&self, code: String, options: ScopedReplCompileOptions) -> ScopedReplProgram {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adopt_compiled(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current_value(&self, name: String, binding: serde_json::Value) -> Option<CarriedValue> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub fn without_compiler_frames(error: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub fn binding_names(pattern: Pattern, visit: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub fn parse_failure(code: String, filename: String, error: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/scoped-repl.ts
pub fn program_syntax_error(code: String, filename: String, offset: f64, message: String) -> SyntaxError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn is_top_level_declaration(state: TransformState) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn noop() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn visitors_without_ancestors_class_declaration(node: serde_json::Value, state: serde_json::Value, c: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn visitors_without_ancestors_for_of_statement(node: serde_json::Value, state: serde_json::Value, c: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn visitors_without_ancestors_function_declaration(node: serde_json::Value, state: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn visitors_without_ancestors_method_definition(node: serde_json::Value, state: serde_json::Value, c: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn visitors_without_ancestors_await_expression(node: serde_json::Value, state: serde_json::Value, c: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn visitors_without_ancestors_return_statement(node: serde_json::Value, state: serde_json::Value, c: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn visitors_without_ancestors_variable_declaration(node: serde_json::Value, state: serde_json::Value, c: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script-await.ts
pub fn process_top_level_await(src: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script.ts
pub fn create_vm_script_evaluator(options: ProgramEvaluatorOptions) -> ProgramEvaluator {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script.ts
pub fn create_script_context() -> Context {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script.ts
pub async fn evaluate_script(code: String, context: Context, imports: Option<VmModuleImportLoader>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/evaluators/vm-script.ts
pub fn compile_script(code: String, options: ScriptOptions) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/execution.ts
pub fn create_execution(ctx: Context, config: ResolvedConfig, processes: PolicyProcesses) -> NodeExecution {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/execution.ts
impl NodeExecution {
    pub fn new(ctx: Context, config: ResolvedConfig, processes: PolicyProcesses, mode: ExecutionMode) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: PtcRunRequest) -> PtcRunSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run(&self, spec: PtcRunSpec, initialization: Option<String>) -> PtcRunResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn release(&self, owner: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/execution.ts
pub fn strip_type_script(source: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/execution.ts
pub fn scoped_repl_mode(output_instructions: String) -> ExecutionMode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/execution.ts
pub fn resolve_mode(config: ResolvedConfig) -> ExecutionMode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/evaluation-ended.ts
impl ImportEvaluationEndedError {
    pub fn new(retains_state: bool, pending: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/module-hooks.ts
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/module-hooks.ts
impl ModuleHooksImportLoader {
    pub fn new(handler: ProgramImportHandler) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn for_file(&self, filename: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run_repl(&self, filename: String, evaluate: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn module_url(&self, exports: std::collections::HashMap<String, serde_json::Value>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
impl VmModuleImportLoader {
    pub fn new(handler: ProgramImportHandler, context: Vm::Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn for_file(&self, filename: String) -> Vm::DynamicModuleLoader<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_open(&self, late: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn callback(&self, referrer: String) -> Vm::DynamicModuleLoader<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn request(&self, specifier: String, referrer: String, attributes: ImportAttributes, phase: String, static_import: serde_json::Value) -> ImportResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn file(&self, url: URL) -> ModuleRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn source_module(&self, url: URL) -> ModuleRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn link(&self, record: ModuleRecord, visited: std::collections::HashSet<ModuleRecord>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dependencies(&self, module: Vm::Module) -> Vec<ModuleRecord> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn module(&self, exports: std::collections::HashMap<String, serde_json::Value>) -> ModuleRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
pub fn resolve_import(specifier: String, parent_url: String) -> ResolveFnOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/imports/vm-modules.ts
pub fn is_source_module(url: URL, format: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/index.ts
impl NodePtcRuntime {
    pub fn program_format(&self) -> PtcProgramFormat {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retains_state(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn execution_instructions(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn drain(&self, reason: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_environment_initializer(&self, program: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sandbox_mode(&self) -> Option<SandboxMode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, owner: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn timeout(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: PtcRunRequest) -> PtcRunSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run(&self, spec: PtcRunSpec) -> PtcRunResult {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn data_descriptor(value: serde_json::Value) -> PropertyDescriptor {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn define_enumerable_data_property(target: serde_json::Value, key: PropertyKey, value: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn append<T>(target: Vec<T>, value: T) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn take_last<T>(target: Vec<T>) -> Option<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn set_has<T>(target: std::collections::HashSet<T>, value: T) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn set_add<T>(target: std::collections::HashSet<T>, value: T) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn set_delete<T>(target: std::collections::HashSet<T>, value: T) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn has_intrinsic_constructor(prototype: serde_json::Value, name: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn is_foreign_intrinsic_object_prototype(value: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn has_plain_array_prototype(value: Vec<serde_json::Value>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn has_plain_object_prototype(value: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn enumerable_string_keys(value: serde_json::Value) -> Option<Vec<String>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn snapshot_ptc_json_value(value: serde_json::Value, is_image: Option<serde_json::Value>) -> Option<PtcJsonValue> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn encode_ptc_json_wire(value: PtcJsonValue, image: Option<serde_json::Value>) -> PtcJsonWire {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn is_dense_array(value: Vec<serde_json::Value>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn keys_contain(keys: Vec<String>, expected: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn parse_wire_token(value: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/json-wire.ts
pub fn decode_ptc_json_wire(input: serde_json::Value, image: Option<serde_json::Value>) -> Option<PtcJsonValue> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/launch.ts
pub fn resolve_launch(config: Option<LaunchConfig>) -> LaunchConfig {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/launch.ts
pub fn bootstrap_args(fs: Pick<FileSystem, String>, config: LaunchConfig, max_message_bytes: f64) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/launch.ts
pub fn script_bootstrap_args(fs: Pick<FileSystem, String>, bootstrap_path: Option<String>, max_message_bytes: f64) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn data_descriptor(value: serde_json::Value) -> PropertyDescriptor {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn define_enumerable_data_property(target: serde_json::Value, key: PropertyKey, value: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn byte_length(text: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn append<T>(target: Vec<T>, value: T) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn take_last<T>(target: Vec<T>) -> Option<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn character_at(text: String, index: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn serialized_character_bytes(character: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn json_string_bytes_up_to(text: String, max_bytes: f64) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn json_value_bytes_up_to(value: PtcJsonValue, max_bytes: f64) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-json.ts
pub fn truncate_json_string_bytes(text: String, max_bytes: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-ledger.ts
pub fn entry_bytes(entry: PtcOutput, available: f64) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-ledger.ts
impl OutputLedger {
    pub fn new(max_bytes: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn admit(&self, entry: PtcOutput, sink: Vec<PtcOutput>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn success(&self, output: Vec<PtcOutput>, value: Option<PtcJsonValue>) -> PtcRunResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn failure(&self, output: Vec<PtcOutput>, error: PtcRunFailure) -> PtcRunResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retain(&self, output: Vec<PtcOutput>, terminal_bytes: f64) -> Pick<PtcRunResult, String> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-stream.ts
pub fn drain_output(stream: Option<Readable>, grace_ms: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/output-stream.ts
pub async fn terminate_process(handle: SubprocessHandle, grace_ms: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/persistent-process.ts
pub fn run_persistent_main(stream: Duplex, max_message_bytes: f64, process_state: ProgramProcess, format: PtcProgramFormat, import_handler: Option<ProgramImportHandler>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/policy-processes.ts
impl PolicyProcesses {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, policy: SandboxExecutionPolicy, release: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait(&self, session_id: Option<SessionId>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, process: Process) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn settle(&self, processes: Vec<Process>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime-node/src/process.ts
pub async fn run_node_main(stream: Duplex, max_message_bytes: f64, process_state: ProgramProcess, default_format: PtcProgramFormat, import_handler: Option<ProgramImportHandler>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/protocol.ts
pub fn record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/protocol.ts
pub fn read_program_result(result: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/rpc.ts
pub fn message_of(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/rpc.ts
pub fn create_process_rpc<Remote, Local>(stream: Duplex, max_message_bytes: f64, functions: Local, event_names: Vec<serde_json::Value>, failure: serde_json::Value) -> BirpcReturn<Remote, Local> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/worker.ts
pub fn message_of(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ptc-runtime/ptc-runtime-node/src/worker.ts
impl ProgramWorker {
    pub fn cleanup_complete(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(ctx: Context, config: ResolvedConfig, policy: SandboxExecutionPolicy, processes: PolicyProcesses, mode: ExecutionMode, retains_state: bool, pending_initialization: Option<String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_idle(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run(&self, spec: PtcRunSpec, bindings: std::collections::HashMap<String, PtcBindingNamespace>) -> PtcRunResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn message(&self, message: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn evaluate(&self, spec: PtcRunSpec, bindings: std::collections::HashMap<String, PtcBindingNamespace>) -> PtcRunResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn interrupt_evaluation(&self, evaluation: Evaluation) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail(&self, kind: serde_json::Value, message: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch(&self, evaluation: Evaluation) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn with_control_failure(&self, message: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn exit_message(&self, outcome: SubprocessOutcome) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_image(&self, image: PtcImage) -> PtcImageWire {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self, cwd: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime/src/image.ts
impl PtcImage {
    pub fn new(path: String, attachment: ImageAttachmentRef) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime/src/index.ts
impl PtcRuntimeError {
    pub fn new(message: String, code: PtcRuntimeErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime/src/index.ts
impl PtcRuntime {
    pub fn program_format(&self) -> PtcProgramFormat {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retains_state(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, owner: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_environment_initializer(&self, program: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn execution_instructions(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sandbox_mode(&self) -> Option<SandboxMode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn timeout(&self) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: PtcRunRequest) -> PtcRunSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run(&self, spec: PtcRunSpec) -> PtcRunResult {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ptc-runtime/ptc-runtime/src/inspectable-value.ts
impl PtcInspectableValue {
    pub fn new(value: serde_json::Value, text: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox-local/src/index.ts
pub fn acl_preparation_failure(step: String, error: serde_json::Value, cleanup_failures: Vec<serde_json::Value>) -> SandboxPreparationError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/index.ts
pub fn default_probe_bwrap(timeout_ms: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/index.ts
pub fn default_probe_seatbelt(seatbelt_exec: String, timeout_ms: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/index.ts
pub fn default_probe_windows_acl(runner_invocation: Vec<String>, timeout_ms: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/index.ts
pub fn assert_positive_finite(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/index.ts
impl LocalSandboxProvider {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn confine(&self, argv: Vec<String>, policy: SandboxPolicy, signal: Option<AbortSignal>) -> ConfinedArgv {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn runner_argv(&self, runner: serde_json::Value, policy: SandboxPolicy) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn windows_acl_runner_argv(&self, policy: SandboxPolicy) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn materialize_acl_grant(&self, session_id: SessionId, workspace_root: String) -> AclTempCapability {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn revoke_acl_grants(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_temp_dir(&self, dir: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn select_runner(&self, mode: ConfinedSandboxMode) -> SelectedRunner {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn chain_verdict(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn probe_runner(&self, runner: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn landlock_launcher(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn seatbelt_exec(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn windows_acl_runner_invocation(&self) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox-local/src/profiles.ts
pub fn bwrap_profile_args(policy: SandboxPolicy) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/profiles.ts
pub fn landlock_profile_args(policy: SandboxPolicy) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/profiles.ts
pub fn sbpl_string(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-local/src/profiles.ts
pub fn seatbelt_profile_args(policy: SandboxPolicy) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-policy/src/index.ts
pub fn is_execution_world_path(path: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-policy/src/index.ts
pub fn resolve_additional_writable_roots(roots: Option<Vec<String>>) -> Option<Vec<String>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-policy/src/index.ts
pub fn render_policy_context(policy: SandboxExecutionPolicy) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-policy/src/index.ts
impl SandboxPolicyService {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn service_init(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: SandboxPolicyRequest) -> SandboxExecutionPolicy {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn session_workspace_root(&self, session: Option<Session>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_writable_root(&self, session: Session, directory: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn override_of(&self, session: Session) -> Option<SandboxMode> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox-policy/src/session-mode.ts
pub fn set_sandbox_mode(session: Session, mode: SandboxMode) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl-skill.ts
pub fn parse_skill(raw: String, path: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl-skill.ts
pub fn register_acl_diagnosis_skill(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn build_explicit_access(sid_ptr: NativePtr, mode: f64, permissions: f64, inheritance: f64) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn lock_file_path(api: Win32Bindings, path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn with_path_lock<T>(api: Win32Bindings, path: String, action: serde_json::Value) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn read_current_security(api: Win32Bindings, path: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn build_low_label_acl(api: Win32Bindings, low_label_sid_ptr: NativePtr) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn has_exact_label(label_acl: NativePtr, low_label_sid_ptr: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn merge_and_apply(api: Win32Bindings, path: String, entries: Buffer, old_acl: Option<NativePtr>, label_edit: LabelEdit, descriptor: Option<NativePtr>, label: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn has_exact_entry(acl: NativePtr, ace_type: f64, inheritance: f64, mask: f64, sid_ptr: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn has_exact_grant(old_acl: NativePtr, sid_ptr: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn has_exact_deny(old_acl: NativePtr, world_sid_ptr: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn has_foreign_grant(old_acl: NativePtr, sid_ptr: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn grant_write(api: Win32Bindings, path: String, sid_ptr: NativePtr, low_label_sid_ptr: NativePtr, world_sid_ptr: NativePtr) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/acl.ts
pub fn revoke_write(api: Win32Bindings, path: String, sid_ptr: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn ffi_types() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn is_invalid_handle(handle: Option<NativePtr>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn encode_uint32(slot: NativePtr, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn ptr_address(ptr: NativePtr) -> Bigint {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn alloc_bytes(length: f64) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn alloc_overlapped() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn decode_ptr_at(buffer: Buffer, offset: f64) -> Option<NativePtr> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn decode_uint8_at(ptr: NativePtr, offset: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn decode_uint16_at(ptr: NativePtr, offset: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn decode_uint32_at(ptr: NativePtr, offset: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn same_sid_at(left: NativePtr, left_offset: f64, right: NativePtr, right_offset: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn bindings() -> Win32Bindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn win32() -> Win32Bindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn win32_sync() -> Win32Bindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/ffi.ts
pub fn get_temp_path(api: Win32Bindings) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/grant.ts
impl AclWriteGrant {
    pub fn new(api: Win32Bindings, sid_ptr: NativePtr, low_label_sid_ptr: NativePtr, world_sid_ptr: NativePtr, write_sid: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(write_sid: String, api: Option<Win32Bindings>) -> AclWriteGrant {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn add(&self, path: String, standing: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn paths(&self) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox-windows-acl/src/index.ts
pub fn free_sid_best_effort(api: Win32Bindings, sid_ptr: Option<NativePtr>, label: String, failures: Vec<serde_json::Value>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/index.ts
impl AclSandbox {
    pub fn new(options: AclSandboxOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn temp_dir(&self) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn init(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spawn(&self, options: AclSandboxSpawnOptions) -> AclSandboxChild {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox-windows-acl/src/path-boundary.ts
pub fn contains_directory(root: String, candidate: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/path-boundary.ts
pub fn is_temp_root_inside_workspace(workspace_root: String, temp_root: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/path-boundary.ts
pub fn assert_temp_root_outside_workspace(workspace_root: String, temp_root: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/path-boundary.ts
pub fn assert_private_temp_disjoint(writable_dirs: Vec<String>, temp_dir: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/runner.ts
impl RunnerFailure {

}


// source: packages/sandbox/sandbox-windows-acl/src/runner.ts
pub fn fail(detail: String) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/runner.ts
pub fn parse_args(raw: Vec<String>) -> ParsedArgs {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/runner.ts
pub fn require_directory(label: String, path: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/runner.ts
pub async fn main() -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/spawn.ts
pub fn spawn_sandboxed(api: Win32Bindings, token: NativePtr, options: serde_json::Value) -> SpawnedNative {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/spawn.ts
pub fn spawn_sandboxed_inherited(api: Win32Bindings, token: NativePtr, options: serde_json::Value) -> SpawnedInherited {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/spawn.ts
pub fn wait_for_exit(api: Win32Bindings, process: NativePtr) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
pub fn open_current_process_token(api: Win32Bindings) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
pub fn find_logon_sid(api: Win32Bindings, token: NativePtr) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
pub fn make_well_known_sid(api: Win32Bindings, r#type: f64) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
pub fn set_token_default_dacl_grant(api: Win32Bindings, token: NativePtr, sid_ptr: NativePtr) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
pub fn restrict_token_integrity(api: Win32Bindings, token: NativePtr, low_label_sid_ptr: NativePtr) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
pub fn build_restricting_sids(sids: Vec<NativePtr>) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/token.ts
pub fn create_restricted_token(api: Win32Bindings, current_token: NativePtr, logon_sid: NativePtr, write_sids: Vec<NativePtr>, known: RestrictingSidSet, mode: String) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/workspace-sid.ts
pub fn workspace_write_sid(workspace_root: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox-windows-acl/src/workspace-sid.ts
pub fn temp_write_sid(temp_dir: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/diagnostics.ts
pub fn is_usable_workdir(path: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/diagnostics.ts
pub fn is_runner_spawn_failure(error: serde_json::Value, runner_program: Option<String>, workdir: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/diagnostics.ts
pub fn classify_runner_failure(exit_code: Option<f64>, stderr: String, rules: Vec<RunnerFailureRule>) -> Option<RunnerFailureMatch> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/diagnostics.ts
pub fn matches_signature(exit_code: Option<f64>, stderr: String, signatures: Vec<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/escalation.ts
impl SandboxEscalationError {
    pub fn new(message: String, code: SandboxEscalationErrorCode) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox/src/escalation.ts
pub fn validate_escalation_args(sandbox_permissions: Option<String>, justification: Option<String>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/escalation.ts
pub fn sandbox_denial_marker(mode: SandboxMode) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/escalation.ts
pub fn escalation_hint_marker(subject: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/escalation.ts
pub fn sandbox_permissions_description(subject: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/escalation.ts
pub async fn approve_escalation<A, C>(request: EscalationRequest, approval: EscalationApproval<A, C>) -> SandboxMode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/index.ts
impl SandboxUnavailableError {
    pub fn new(mode: ConfinedSandboxMode, detail: Option<String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox/src/index.ts
impl SandboxPreparationError {
    pub fn new(message: String, code: SandboxPreparationErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox/src/index.ts
impl SandboxProvider {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn confine(&self, argv: Vec<String>, policy: SandboxPolicy, signal: Option<AbortSignal>) -> ConfinedArgv {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox/src/locales.ts
pub fn en_escalation(mode: String, justification: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/locales.ts
pub fn escalation_display_reason(mode: String, justification: String) -> std::collections::HashMap<String, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/roots.ts
impl SandboxInvalidRootError {
    pub fn new(path: String, detail: String, subject: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/sandbox/sandbox/src/roots.ts
pub fn additional_root(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/roots.ts
pub fn canonical_path(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/roots.ts
pub fn workspace_writable_roots(policy: SandboxExecutionPolicy) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/sandbox/sandbox/src/roots.ts
pub fn writable_roots(policy: SandboxExecutionPolicy) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/bash-local/src/index.ts
pub fn final_output(reader: SubprocessOutputReader) -> CollectedOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/bash-local/src/index.ts
pub fn assert_positive_finite(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/bash-local/src/index.ts
pub fn assert_serviceable_bash_config(config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/bash-local/src/index.ts
impl LocalBashExecutor {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: ShellExecRequest) -> ShellExecSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spawn_spec(&self, spec: ShellExecSpec, argv: Vec<String>, stdout_max_bytes: f64, signal: Option<AbortSignal>) -> SubprocessSpawnSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collected(handle: SubprocessHandle) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute(&self, spec: ShellExecSpec) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute_argv(&self, spec: ShellExecSpec, argv_or_prepare: serde_json::Value, on_started: Option<serde_json::Value>) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_process_done(&self, proc: ShellProcess, stderr: String, provider_rejected: bool, provider_error: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/shell/bash-sandbox/src/helpers.ts
pub fn classify_denial(result: ShellRunResult, signatures: Vec<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/bash-sandbox/src/index.ts
impl SandboxBashExecutor {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sandbox_mode(&self) -> SandboxMode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: ShellExecRequest) -> ShellExecSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute(&self, spec: ShellExecSpec) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decorate_result(ex: ShellExecution, map: serde_json::Value, map_error: Option<serde_json::Value>) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_process_done(&self, proc: ShellProcess, stderr: String, provider_rejected: bool, provider_error: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn confine(&self, command: String, policy: SandboxPolicy, signal: Option<AbortSignal>) -> ConfinedArgv {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/shell/pwsh-local/src/index.ts
pub fn final_output(reader: SubprocessOutputReader) -> CollectedOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-local/src/index.ts
pub fn assert_positive_finite(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-local/src/index.ts
pub fn assert_serviceable_pwsh_config(config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-local/src/index.ts
impl PwshLocalExecutor {
    pub fn pwsh_path(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: ShellExecRequest) -> ShellExecSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn argv(&self, spec: ShellExecSpec) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spawn_spec(&self, spec: ShellExecSpec, stdout_max_bytes: f64, signal: Option<AbortSignal>, argv: Vec<String>) -> SubprocessSpawnSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collected(handle: SubprocessHandle) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute(&self, spec: ShellExecSpec) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute_argv(&self, spec: ShellExecSpec, argv_or_prepare: serde_json::Value, on_started: Option<serde_json::Value>) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_process_done(&self, proc: ShellProcess, stderr: String, provider_rejected: bool, provider_error: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/shell/pwsh-local/src/resolve.ts
pub fn candidate_pwsh_paths(env: NodeJS::ProcessEnv) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-local/src/resolve.ts
pub fn candidate_exists(candidate: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-local/src/resolve.ts
pub fn resolve_pwsh_path(configured: Option<String>, env: NodeJS::ProcessEnv, platform: NodeJS::Platform) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-sandbox/src/helpers.ts
pub fn is_usable_workdir(path: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-sandbox/src/helpers.ts
pub fn is_runner_spawn_failure(error: serde_json::Value, runner_program: Option<String>, workdir: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-sandbox/src/helpers.ts
pub fn classify_denial(result: ShellRunResult, signatures: Vec<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-sandbox/src/helpers.ts
pub fn classify_runner_failure(exit_code: Option<f64>, stderr: String, rules: Vec<RunnerFailureRule>) -> Option<RunnerFailureMatch> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-sandbox/src/helpers.ts
pub fn matches_signature(exit_code: Option<f64>, stderr: String, signatures: Vec<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/pwsh-sandbox/src/index.ts
impl SandboxPwshExecutor {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sandbox_mode(&self) -> SandboxMode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: ShellExecRequest) -> ShellExecSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute(&self, spec: ShellExecSpec) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decorate_result(ex: ShellExecution, map: serde_json::Value, map_error: Option<serde_json::Value>) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_process_done(&self, proc: ShellProcess, stderr: String, provider_rejected: bool, provider_error: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn confine(&self, spec: ShellExecSpec, policy: SandboxPolicy, signal: Option<AbortSignal>) -> ConfinedArgv {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/shell/shell-env/src/error.ts
impl ShellEnvError {
    pub fn new(message: String, code: ShellEnvErrorCode) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/shell/shell-env/src/index.ts
impl ShellEnvRegistry {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, contributor: BashEnvContributor) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn collect(&self, execution: ToolExecution) -> DshEnvironment {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self) -> Vec<BashEnvVariableInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/shell/shell-env/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/shell/src/index.ts
impl ShellExecutor {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sandbox_mode(&self) -> Option<SandboxMode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, request: ShellExecRequest) -> ShellExecSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn execute(&self, spec: ShellExecSpec) -> ShellExecution {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/shell/shell/src/render.ts
pub fn parse_exit_status(text: String) -> ParsedExitStatus {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn maybe_truncate(content: String, max_output_chars: f64, incomplete: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn markers() -> CommandMarkers {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn quote_for_bash(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn wrap_command(command: String, marker: CommandMarkers) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn trim_trailing_newline(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn command_output(snapshot: RetainedOutput, marker: CommandMarkers) -> Option<CapturedOutput> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn partial_output(snapshot: RetainedOutput, marker: CommandMarkers, fallback: String, fallback_truncated: serde_json::Value) -> CapturedOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub async fn pause() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn next_scrollback_offset(page: TerminalReadResult, offset: f64) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn retained_scrollback(ctx: Context, owner: Agent, id: TerminalSessionId, latest: serde_json::Value) -> RetainedOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn render_captured(output: CapturedOutput, max_output_chars: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn append_status_marker(content: String, marker: Option<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn render_shell_exit_status(content: String, exit_code: Option<f64>, signal: Option<NodeJS::Signals>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub async fn respond_to_session_exit(ctx: Context, shells: PersistentShells, owner: Agent, id: TerminalSessionId, status: serde_json::Value, marker: CommandMarkers, fallback: String, fallback_truncated: bool, config: ResolvedConfig) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn persistent_shells(ctx: Context, config: ResolvedConfig) -> PersistentShells {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub async fn execute_command(ctx: Context, shells: PersistentShells, owner: Agent, command: String, config: ResolvedConfig, upstream: AbortSignal) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn register_persistent_bash(ctx: Context, config: ResolvedConfig) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash-persistent/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/background.ts
pub fn sandbox_notes(sandbox: Option<ShellSandboxInfo>, escalation_modes: Vec<SandboxMode>) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/background.ts
pub fn process_outcome(proc: ShellProcess, escalation_modes: Vec<SandboxMode>) -> JobOutcome {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/background.ts
pub fn process_sources(proc: Option<serde_json::Value>) -> Vec<JobOutputSource> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/background.ts
pub fn ring_delta(chunks: Vec<JobChunk>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/background.ts
pub fn process_job(start: serde_json::Value, outcome: serde_json::Value) -> ProcessJobHooks {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn reject_unadvertised_args(args: serde_json::Value, advertised: AdvertisedArgs) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn validate_bash_args(args: BashToolArgs, effective_mode: Option<SandboxMode>, advertised: AdvertisedArgs) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn bash_description() -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn present_bash_call(args: BashCallArgs) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn present_bash_result(args: serde_json::Value, result: ToolResult) -> Option<ToolResultView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn resolve_workdir(model_workdir: Option<String>, session_cwd: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn canonical_bash_result(result: ShellRunResult, cwd: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn tool_aborted() -> HarnessError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn launch_failure(error: serde_json::Value, signal: AbortSignal) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/render.ts
pub fn stream_text(output: CollectedOutput) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/render.ts
pub fn render_result(result: serde_json::Value, escalation_modes: Vec<SandboxMode>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/render.ts
pub fn render_promoted(promoted: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-bash/src/render.ts
pub fn render_job_read(delta: String, lossy: bool, spill_paths: Vec<String>, sandbox: Option<ShellSandboxInfo>, escalation_modes: Vec<SandboxMode>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn maybe_truncate(content: String, max_output_chars: f64, incomplete: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn markers() -> CommandMarkers {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn quote_for_pwsh(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn wrap_command(command: String, marker: CommandMarkers) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn trim_trailing_newline(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn command_output(snapshot: RetainedOutput, marker: CommandMarkers, wrapper: String) -> Option<CapturedOutput> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn partial_output(snapshot: RetainedOutput, marker: CommandMarkers, wrapper: String, fallback: String, fallback_truncated: serde_json::Value) -> CapturedOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub async fn pause() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn next_scrollback_offset(page: TerminalReadResult, offset: f64) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn retained_scrollback(ctx: Context, owner: Agent, id: TerminalSessionId, latest: serde_json::Value) -> RetainedOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn render_captured(output: CapturedOutput, max_output_chars: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn append_status_marker(content: String, marker: Option<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn render_shell_exit_status(content: String, exit_code: Option<f64>, signal: Option<NodeJS::Signals>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub async fn respond_to_session_exit(ctx: Context, shells: PersistentShells, owner: Agent, id: TerminalSessionId, status: serde_json::Value, marker: CommandMarkers, wrapped: String, fallback: String, fallback_truncated: bool, config: ResolvedConfig) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn persistent_shells(ctx: Context, config: ResolvedConfig) -> PersistentShells {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub async fn execute_command(ctx: Context, shells: PersistentShells, owner: Agent, command: String, config: ResolvedConfig, upstream: AbortSignal) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn register_persistent_pwsh(ctx: Context, config: ResolvedConfig) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh-persistent/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/background.ts
pub fn sandbox_notes(sandbox: Option<ShellSandboxInfo>, escalation_modes: Vec<SandboxMode>) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/background.ts
pub fn process_outcome(proc: ShellProcess, escalation_modes: Vec<SandboxMode>) -> JobOutcome {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/background.ts
pub fn process_sources(proc: Option<serde_json::Value>) -> Vec<JobOutputSource> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/background.ts
pub fn ring_delta(chunks: Vec<JobChunk>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/background.ts
pub fn process_job(start: serde_json::Value, outcome: serde_json::Value) -> ProcessJobHooks {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn reject_unadvertised_args(args: serde_json::Value, advertised: AdvertisedArgs) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn validate_pwsh_args(args: PwshToolArgs, advertised: AdvertisedArgs) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn pwsh_description(windows_sandbox: bool) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn resolve_workdir(model_workdir: Option<String>, session_cwd: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn canonical_pwsh_result(result: ShellRunResult, cwd: String) -> PwshForegroundResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn tool_aborted() -> HarnessError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn launch_failure(error: serde_json::Value, signal: AbortSignal) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/render.ts
pub fn stream_text(output: CollectedOutput) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/render.ts
pub fn render_pwsh_result(result: RenderablePwshResult, escalation_modes: Vec<SandboxMode>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/render.ts
pub fn render_pwsh_promoted(promoted: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/shell/tool-pwsh/src/render.ts
pub fn render_pwsh_job_read(delta: String, lossy: bool, spill_paths: Vec<String>, sandbox: Option<ShellSandboxInfo>, escalation_modes: Vec<SandboxMode>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/fs-ssh/src/index.ts
impl SshFileSystem {
    pub fn sandbox_mode(&self) -> SandboxMode {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve(&self, path: String, opts: Option<serde_json::Value>) -> FsTarget {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process_path(&self, target: FsTarget) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn file_url(&self, target: FsTarget) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn contains(&self, parent: FsTarget, child: FsTarget) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stat(&self, target: FsTarget, signal: Option<AbortSignal>) -> Option<FsInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn lstat(&self, path: String, opts: Option<serde_json::Value>, signal: Option<AbortSignal>) -> Option<FsPathInfo> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_text(&self, target: FsTarget, signal: Option<AbortSignal>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stream_text(&self, target: FsTarget, signal: Option<AbortSignal>) -> AsyncIterable<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_bytes(&self, target: FsTarget, signal: Option<AbortSignal>, max_bytes: f64) -> Uint8Array {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_byte_range(&self, target: FsTarget, range: serde_json::Value, signal: Option<AbortSignal>) -> Uint8Array {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list_dir(&self, target: FsTarget, signal: Option<AbortSignal>) -> Vec<FsDirEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write_text(&self, target: FsTarget, content: String, expected: Option<FsWriteIntent>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsWriteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn edit_text(&self, target: FsTarget, edit: FsEditRequest, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn patch_text(&self, target: FsTarget, hunks: serde_json::Value, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsEditOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn delete_file(&self, target: FsTarget, expected: Option<serde_json::Value>, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsDeleteOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn move_file(&self, source: FsTarget, destination: FsTarget, options: serde_json::Value, signal: Option<AbortSignal>, sandbox_policy: Option<SandboxExecutionPolicy>) -> FsMoveOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn call(&self, method: String, params: serde_json::Value, schema: Z::ZodType<T>, signal: Option<AbortSignal>) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/sandbox-ssh/src/index.ts
impl SshSandboxProvider {
    pub async fn confine(&self, argv: Vec<String>, policy: SandboxPolicy, signal: Option<AbortSignal>) -> ConfinedArgv {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/ssh-helper-runtime/src/index.ts
pub async fn run_ssh_helper_runtime() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/helper-entry.ts
pub async fn main() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/helper-processes.ts
pub async fn close_endpoint(endpoint: Endpoint) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/helper-processes.ts
impl CollectedOutputForwarder {
    pub fn new(socket: Socket, collector: OutputCollector, max_bytes: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn offer(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn flush(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn finish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/ssh/src/helper-processes.ts
impl RemoteProcesses {
    pub fn new(ctx: Context, root: String, limit: f64, preparation_ms: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn prepare(&self, raw: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self, id: SshProcessId, signal: Option<AbortSignal>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start_once(&self, id: SshProcessId, record: ProcessRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn done(&self, id: SshProcessId) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait(&self, id: SshProcessId, signal: Option<AbortSignal>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn terminate(&self, id: SshProcessId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn terminal(&self, id: SshProcessId, operation: String, value: Option<String>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resize_terminal(&self, id: SshProcessId, cols: f64, rows: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn release(&self, id: SshProcessId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn record(&self, id: SshProcessId) -> ProcessRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn finish_failed(&self, id: SshProcessId, record: ProcessRecord, result: Completion) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn remember_completed(&self, id: SshProcessId, record: ProcessRecord, result: Completion) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track_cleanup(&self, work: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn endpoint(&self, path: String) -> Endpoint {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/ssh/src/helper.ts
pub async fn services() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/helper.ts
pub async fn run_ssh_helper(transport: HelperTransport) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/index.ts
impl SshConnection {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn service_init(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ptc_launch(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn request(&self, method: String, params: serde_json::Value, result: Z::ZodType<T>, signal: Option<AbortSignal>, wait: bool) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn connect_stream(&self, endpoint: SshStreamEndpoint, signal: Option<AbortSignal>) -> Socket {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn establish_stream(&self, endpoint: SshStreamEndpoint, signal: Option<AbortSignal>) -> Socket {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose_once(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn control_path(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_open(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, operation: T) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn control_command(&self, args: Vec<String>, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail(&self, error: Error) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self) -> Hello {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/ssh/src/protocol.ts
pub fn request_class(method: String) -> RequestClass {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/protocol.ts
pub fn operation_error(error: serde_json::Value) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/protocol.ts
impl RemoteOperationError {
    pub fn new(message: String, code: Option<String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/ssh/src/protocol.ts
impl SshRpcPeer {
    pub fn new(input: Readable, output: Writable, max_frame_bytes: f64, max_pending: f64, handler: Option<RequestHandler>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn request(&self, method: String, params: serde_json::Value, schema: Z::ZodType<T>, signal: Option<AbortSignal>) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn send(&self, frame: Frame) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_frames(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn receive(&self, frame: Frame) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn at_capacity(&self, kind: RequestClass, requests: Iterable<serde_json::Value>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/ssh/src/schemas.ts
pub fn output_snapshot_frame_limit(max_bytes: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/ssh/src/stream-security.ts
pub async fn authenticate_stream(socket: Socket, capability: String, timeout_ms: f64, signal: Option<AbortSignal>) -> TLSSocket {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/subprocess-ssh/src/index.ts
pub fn environment(env: Option<NodeJS::ProcessEnv>) -> Option<std::collections::HashMap<String, Option<String>>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/ssh/subprocess-ssh/src/index.ts
impl RemoteCleanupError {

}


// source: packages/ssh/subprocess-ssh/src/index.ts
impl RemoteProcess {
    pub fn new(ssh: SshConnection, spec: SubprocessSpawnSpec) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_streams(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_exit(&self, signal: Option<AbortSignal>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn observe_exit(&self, signal: Option<AbortSignal>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn drain_output(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/ssh/subprocess-ssh/src/index.ts
impl SshSubprocessRuntime {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_executable(&self, command: String, env: Option<Readonly<std::collections::HashMap<String, String>>>, signal: Option<AbortSignal>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminal_environment(&self, signal: Option<AbortSignal>) -> SubprocessTerminalEnvironment {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spawn(&self, spec: SubprocessSpawnSpec) -> SubprocessHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn spawn_terminal(&self, spec: SubprocessTerminalSpawnSpec) -> SubprocessTerminalHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create_terminal(&self, spec: SubprocessTerminalSpawnSpec, signal: AbortSignal) -> SubprocessTerminalHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/bin.ts
pub async fn run_selected_subprocess_runner(selection: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/control-spawn.ts
pub fn control_pipe(child: serde_json::Value, control: Option<String>) -> Option<Duplex> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/control-spawn.ts
pub fn control_environment<T>(env: T, control: Option<String>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/index.ts
pub fn load_node_pty() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/index.ts
impl LocalSubprocessRuntime {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate_for_host_exit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose_managed_processes(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_executable(&self, command: String, env: Option<Readonly<std::collections::HashMap<String, String>>>, signal: Option<AbortSignal>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn executable_candidates(&self, command: String, env: NodeJS::ProcessEnv) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spawn(&self, spec: SubprocessSpawnSpec) -> SubprocessHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn watch_linux_scope_start(&self, done: serde_json::Value, generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn select_containment_mode(&self, kind: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn warn_fallback(&self, platform: NodeJS::Platform, kind: String, selected_reason: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn terminal_environment(&self, signal: Option<AbortSignal>) -> SubprocessTerminalEnvironment {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn spawn_terminal(&self, spec: SubprocessTerminalSpawnSpec) -> SubprocessTerminalHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/index.ts
pub async fn is_executable_file(path: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/index.ts
pub fn environment_value(env: NodeJS::ProcessEnv, name: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-execve.ts
pub fn system_error(errno: f64, syscall: String, path: Option<String>) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-execve.ts
pub fn load_linux_execve() -> LinuxExecve {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope-selector.ts
impl LinuxScopeSelector {
    pub fn new(observe: LinuxScopeObservations) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn select(&self) -> LinuxScopeDecision {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scope_not_started(&self, generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn probe(&self, trigger: LinuxProbeTrigger) -> LinuxScopeDecision {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn manager_environment() -> NodeJS::ProcessEnv {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn quiet_systemd_environment() -> NodeJS::ProcessEnv {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn query_systemctl(command: String, args: Vec<String>) -> SystemctlResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn unit_stem(prefix: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn sleep_with_abort(delay_ms: f64, signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn probe_linux_bootstrap(internals: LinuxScopeInternals) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn probe_linux_scope(internals: LinuxScopeInternals) -> Option<LiteralArgvOptions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn probe_linux_native(internals: LinuxScopeInternals) -> Option<LiteralArgvOptions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn probe_linux_manager(internals: LinuxScopeInternals) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn unix_socket_listener(path: String, table: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn linux_manager_listener(internals: LinuxScopeInternals) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn systemd_run_identity(internals: LinuxScopeInternals) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn confirm_linux_manager(internals: LinuxScopeInternals) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
impl LinuxScopeNotStartedError {

}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
impl LinuxScopeStartup {
    pub fn new(files: LinuxLaunchFiles, kind: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_outcome(&self, outcome: SubprocessOutcome) -> SubprocessOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
impl SystemdScopeOwner {
    pub fn new(unit: String, startup: LinuxScopeStartup, direct: DirectRange, systemctl: String, run_sync: serde_json::Value, query: serde_json::Value, sleep: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inspect_task_count(&self) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal(&self, signal: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate_for_host_exit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn observe_request_consumption(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn absent_unit(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn empty_range(&self, tasks_current: Option<f64>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_empty_range(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn parse_unit_state(&self, stdout: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn range_active(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn wake_observation(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_poll(&self, delay_ms: f64, generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_exit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cleanup(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn scope_args(unit_base: String, literal_argv: LiteralArgvOptions, invocation: RunnerInvocation, argv: Vec<String>) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn direct_outcome(child: ReturnType<serde_json::Value>, startup: LinuxScopeStartup) -> SubprocessOutcome {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn signal_linux_direct_process(pid: f64, send: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn signal_child_group(child: ReturnType<serde_json::Value>, signal: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn prepare_linux_terminal_scope(spec: SubprocessTerminalSpawnSpec, target_env: std::collections::HashMap<String, String>, literal_argv: LiteralArgvOptions, internals: LinuxScopeInternals) -> LinuxTerminalScopeLaunch {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/linux-scope.ts
pub fn launch_linux_scope(spec: SubprocessSpawnSpec, target_env: std::collections::HashMap<String, String>, literal_argv: LiteralArgvOptions, internals: LinuxScopeInternals) -> ManagedProcessLaunch {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/managed-owner.ts
pub async fn wait_with_abort(pending: (), signal: Option<AbortSignal>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/output.ts
pub fn private_spill_dir() -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/output.ts
pub fn report_spill_failure_to_stderr(error: serde_json::Value, label: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/output.ts
pub fn log_spill_failure(logger: serde_json::Value, owner: String) -> SpillFailureReporter {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/output.ts
pub fn prepare_managed_process_binding(internals: serde_json::Value) -> ManagedProcessBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/output.ts
impl OutputCollector {
    pub fn new(max_bytes: f64, label: String, spill: Option<SpillOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn push(&self, chunk: Buffer) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spill_all(&self, spill: SpillOptions, chunk: Buffer) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn discard_spill(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_from(&self, from_byte: f64) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn seal(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn finalize(&self) -> CollectedOutput {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_read_file(path: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_read_dir(path: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_read_link(path: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_stat(path: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_open(path: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_read(fd: serde_json::Value, buffer: serde_json::Value, length: serde_json::Value, position: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_exec(file: serde_json::Value, args: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn default_internals_kill(pid: serde_json::Value, signal: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn parse_proc_stat(text: String) -> Option<ProcStat> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn read_linux_stat(internals: ProcessInspectorInternals, pid: f64) -> Option<ProcStat> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn linux_device_number(value: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn read_linux_terminal_device(internals: ProcessInspectorInternals, pid: f64, tty_device: f64, tid: Option<f64>) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn linux_process_group_live_member(process_group_id: f64, known_member: Option<f64>, internals: ProcessInspectorInternals) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn numeric_entries(internals: ProcessInspectorInternals, path: String) -> Option<Vec<f64>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn read_syscall(internals: ProcessInspectorInternals, pid: f64, tid: f64) -> Option<SyscallInfo> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn read_memory(internals: ProcessInspectorInternals, pid: f64, address: f64, length: f64) -> Option<Buffer> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn fd_set_has_stdin(internals: ProcessInspectorInternals, pid: f64, address: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn poll_has_stdin(internals: ProcessInspectorInternals, pid: f64, address: f64, count: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn epoll_has_stdin(internals: ProcessInspectorInternals, pid: f64, tid: f64, epfd: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn linux_syscall_tables(arch: NodeJS::Architecture) -> Option<Vec<SyscallTable>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn syscall_waits_on_stdin(internals: ProcessInspectorInternals, pid: f64, tid: f64, syscall: SyscallInfo, tables: Vec<SyscallTable>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
impl PosixProcessInspector {
    pub fn new(internals: ProcessInspectorInternals) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn foreground_pgid(&self, shell_pid: f64) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_stdin_waiting(&self, pgid: f64, shell_pid: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> ProcessSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_alive(&self, identity: ProcessIdentity) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal_group(&self, pgid: f64, signal: SubprocessTerminalSignal) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal_process(&self, identity: ProcessIdentity, signal: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn quiescent(state: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
impl PosixProcessSnapshot {
    pub fn new(rows: Vec<ProcessRow>, complete: bool) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn tree(&self, root_pid: f64) -> Vec<ProcessIdentity> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn session(&self, session_id: f64) -> Vec<ProcessIdentity> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn alive(&self, identity: ProcessIdentity) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn process_tree(entries: Vec<ProcessTreeEntry>, root_pid: f64) -> Vec<ProcessIdentity> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
impl LinuxProcessInspector {
    pub fn new(arch: NodeJS::Architecture, internals: ProcessInspectorInternals) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn foreground_pgid(&self, shell_pid: f64) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_stdin_waiting(&self, pgid: f64, shell_pid: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_alive(&self, identity: ProcessIdentity) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> ProcessSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn mac_process_table(internals: ProcessInspectorInternals) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
impl MacProcessInspector {
    pub fn foreground_pgid(&self, shell_pid: f64) -> Option<f64> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_stdin_waiting(&self, pgid: f64, shell_pid: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_alive(&self, identity: ProcessIdentity) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> ProcessSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/process-inspector.ts
pub fn create_process_inspector(platform: NodeJS::Platform, arch: NodeJS::Architecture, internals: ProcessInspectorInternals) -> ProcessInspector {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn spawn_runner_invocation() -> RunnerInvocation {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn runner_invocation_available(invocation: RunnerInvocation) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn runner_environment(selection: String, invocation: Option<RunnerInvocation>) -> NodeJS::ProcessEnv {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn consume_runner_selection(env: NodeJS::ProcessEnv) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn parse_runner_target_argv(argv: Vec<String>) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn runner_stdio(spec: SubprocessSpawnSpec, ipc: bool, stdin_carrier: serde_json::Value) -> Exclude<StdioOptions, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn windows_environment_value(env: Readonly<std::collections::HashMap<String, Option<String>>>, name: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn executable_candidate_exists(candidate: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn windows_path_directories(path: String) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn windows_file_name_start(command: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn windows_search_path_join(directory: String, name: String, cwd: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn windows_executable_names(command: String, name: String) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn resolve_windows_executable(command: String, cwd: String, env: Readonly<std::collections::HashMap<String, String>>, exists: serde_json::Value, current_env: Readonly<std::collections::HashMap<String, Option<String>>>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn throw_null_byte_error(property: String, value: String, argument: bool) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn validate_no_null_byte(property: String, value: String, argument: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-launch.ts
pub fn target_environment(spec: serde_json::Value) -> std::collections::HashMap<String, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn is_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn has_exact_keys(value: std::collections::HashMap<String, serde_json::Value>, required: Vec<String>, optional: Vec<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn is_string_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn is_serialized_runner_error(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn parse_error_result(value: std::collections::HashMap<String, serde_json::Value>) -> LinuxStartupError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn create_linux_launch_files(request: LinuxLaunchRequest) -> LinuxLaunchFiles {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn linux_launch_files_from_locator(request_path: String) -> LinuxLaunchFiles {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn consume_linux_launch_request(request_path: String) -> LinuxLaunchRequest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn is_stdio_fd_list(value: serde_json::Value) -> Vec<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn write_linux_startup_error(files: LinuxLaunchFiles, error: LinuxStartupError) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn read_linux_startup_error(path: String) -> Option<LinuxStartupError> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn parse_windows_start_request(value: serde_json::Value) -> WindowsStartRequest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn is_windows_terminate_request(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn parse_windows_runner_result(value: serde_json::Value) -> WindowsRunnerResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn serialize_runner_error(error: serde_json::Value) -> SerializedRunnerError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn deserialize_runner_error(serialized: SerializedRunnerError) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn cleanup_linux_launch_files(files: LinuxLaunchFiles) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/runner-protocol.ts
pub fn remove_linux_launch_files(files: LinuxLaunchFiles) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/shell-activity.ts
pub fn quote(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/shell-activity.ts
impl ShellActivity {
    pub fn new(directory: String, argv: Vec<String>, env: std::collections::HashMap<String, String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inspect(&self, pid: f64) -> SubprocessTerminalActivity {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/shell-activity.ts
pub fn prepare_shell_activity(spec: SubprocessTerminalSpawnSpec, env: std::collections::HashMap<String, String>, platform: NodeJS::Platform) -> Option<ShellActivity> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn default_internals_execve(args: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn node_spawn_error(syscall: String, code: String, path: Option<String>) -> SerializedRunnerError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn as_spawn_error(error: serde_json::Value, program: String) -> SerializedRunnerError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn windows_path_not_found_error(program: String) -> SerializedRunnerError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn windows_start_cancelled_error() -> SerializedRunnerError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn linux_path_not_found_error(program: String) -> NodeJS::ErrnoException {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn exec_linux_file(file: String, argv: Vec<String>, request: LinuxLaunchRequest, internals: SpawnRunnerInternals) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn exec_linux_target(request: LinuxLaunchRequest, argv: Vec<String>, internals: SpawnRunnerInternals) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn run_linux(locator: String, argv: Vec<String>, host: RunnerHost, internals: SpawnRunnerInternals) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub fn send_message(host: RunnerHost, result: WindowsRunnerResult) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
impl WindowsJobRunner {
    pub fn new(argv: Vec<String>, host: RunnerHost, internals: SpawnRunnerInternals) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self, request: WindowsStartRequest) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request_termination(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate_owned_job(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn poll(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn publish_terminal_result(&self, result: WindowsRunnerResult, exit_code: Option<f64>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn runner_failure(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn deliver_runner_error(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_owned_job(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn finish(&self, exit_code: f64, disconnect: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub async fn run_spawn_runner(selection: String, argv: Vec<String>, host: RunnerHost, internals: SpawnRunnerInternals) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn-runner.ts
pub async fn report_spawn_runner_failure(selection: Option<String>, error: serde_json::Value, host: RunnerHost) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn child_env(extra: Option<Readonly<NodeJS::ProcessEnv>>) -> NodeJS::ProcessEnv {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn sleep_tick() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn kill_group(pid: Option<f64>, sig: NodeJS::Signals) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn taskkill_process_tree(pid: Option<f64>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn signal_tree(platform: NodeJS::Platform, pid: Option<f64>, sig: NodeJS::Signals, child: ChildProcess, taskkill: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn validate_subprocess_spec(spec: SubprocessSpawnSpec) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn direct_child_result(child: ChildProcess) -> SubprocessOutcome {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn fallback_owner(platform: NodeJS::Platform, pid: Option<f64>, child: ChildProcess, taskkill: serde_json::Value, linux_group_live_member: Option<serde_json::Value>, direct: SubprocessOutcome) -> BoundProcessOwner {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn bind_managed_process(spec: SubprocessSpawnSpec, launch: ManagedProcessLaunch, internals: Pick<SpawnInternals, String>) -> LocalSubprocessHandle {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/spawn.ts
pub fn spawn_subprocess(spec: SubprocessSpawnSpec, internals: SpawnInternals) -> LocalSubprocessHandle {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/terminal.ts
pub fn delay(ms: f64, signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/terminal.ts
pub async fn race_with_delay<T, U>(operation: T, ms: f64, timeout: U) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/terminal.ts
pub fn signal_name(number: Option<f64>) -> Option<NodeJS::Signals> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/terminal.ts
impl LocalTerminalHandle {
    pub fn new(terminal: IPty, inspector: ProcessInspector, grace_ms: f64, platform: NodeJS::Platform, managed_owner: Option<BoundProcessOwner>, resolve_managed_outcome: Option<serde_json::Value>, shell_activity: Option<Pick<ShellActivity, String>>, on_quiescence: Option<serde_json::Value>, observe_shell_exit: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn running(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write(&self, data: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resize(&self, cols: f64, rows: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn inspect_foreground(&self) -> Option<SubprocessTerminalForeground> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn inspect_activity(&self) -> SubprocessTerminalActivity {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn signal_foreground(&self, signal: SubprocessTerminalSignal) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate_for_host_exit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn force_stop_shell(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn survivors(&self, members: Vec<ProcessIdentity>, observed: ProcessSnapshot) -> Vec<ProcessIdentity> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn descendants(&self, observed: ProcessSnapshot) -> Vec<ProcessIdentity> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_members(&self, members: Vec<ProcessIdentity>) -> Vec<ProcessIdentity> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal_members(&self, members: Vec<ProcessIdentity>, signal: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn force_stop_descendants(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn union_members(&self, groups: Vec<Vec<ProcessIdentity>>) -> Vec<ProcessIdentity> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stop_descendants(&self) -> Vec<ProcessIdentity> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stop_shell(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stop_shell_windows(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_windows_shell_exit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close_once(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cleanup_managed_owner(&self, owner: BoundProcessOwner) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close_managed_range(&self, owner: BoundProcessOwner) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle_exit_if_gone(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn windows_process_tree(entries: Vec<ProcessEntry>, root_pid: f64, started: Option<serde_json::Value>) -> Vec<ProcessIdentity> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
impl WindowsProcessInspector {
    pub fn new(internals: WindowsProcessInspectorInternals) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn foreground_pgid(&self, shell_pid: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_stdin_waiting(&self, pgid: f64, shell_pid: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_alive(&self, identity: ProcessIdentity) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> ProcessSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal_group(&self, pgid: f64, signal: SubprocessTerminalSignal) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal_process(&self, identity: ProcessIdentity, signal: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn create_windows_process_inspector(internals: WindowsProcessInspectorInternals) -> WindowsProcessInspector {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn taskkill_tree(pid: f64, force: bool) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn is_invalid_handle(value: Option<NativePtr>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn win32_structs() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn win32_bindings() -> Win32Bindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn alloc_native(r#type: serde_json::Value, count: f64) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn snapshot_windows_processes(bindings: Win32Bindings) -> Vec<ProcessEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn windows_process_state(bindings: Win32Bindings, pid: f64) -> Option<WindowsProcessState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-inspector.ts
pub fn default_windows_process_internals() -> WindowsProcessInspectorInternals {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-job.ts
pub fn runner_ipc_failure(error: serde_json::Value) -> SubprocessError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-job.ts
pub fn is_windows_start_cancellation_error(error: SerializedRunnerError) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-job.ts
pub fn probe_windows_job(internals: WindowsJobInternals) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess-local/src/windows-job.ts
impl WindowsJobOwner {
    pub fn new(runner: RunnerProcess, exited: (), direct_result_type: Option<serde_json::Value>, fail_infrastructure: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal(&self, signal: String, cancellation_reason: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn map_start_failure(&self, failure: serde_json::Value, serialized: SerializedRunnerError) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_exit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminate_for_host_exit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess-local/src/windows-job.ts
pub fn launch_windows_job(spec: SubprocessSpawnSpec, target_env: std::collections::HashMap<String, String>, internals: WindowsJobInternals) -> ManagedProcessLaunch {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess/src/control.ts
pub fn open_inherited_control_channel() -> Duplex {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess/src/error.ts
impl SubprocessError {
    pub fn new(message: String, code: SubprocessErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess/src/error.ts
impl SubprocessExecutableNotFoundError {
    pub fn new(message: String, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/subprocess/src/error.ts
pub fn subprocess_spawn_failure(error: serde_json::Value, program: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess/src/index.ts
pub fn scrubbed_parent_env() -> std::collections::HashMap<String, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/subprocess/src/index.ts
impl SubprocessRuntime {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_executable(&self, command: String, env: Option<Readonly<std::collections::HashMap<String, String>>>, signal: Option<AbortSignal>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn terminal_environment(&self, signal: Option<AbortSignal>) -> SubprocessTerminalEnvironment {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spawn(&self, spec: SubprocessSpawnSpec) -> SubprocessHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spawn_terminal(&self, spec: SubprocessTerminalSpawnSpec) -> SubprocessTerminalHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/win32-process/src/control-stdio.ts
pub fn inherited_control_stdio(api: Pick<Win32ProcessBindings, String>, stdio: InheritedControlStdio) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/errors.ts
impl Win32Error {
    pub fn new(api: String, win32_code: f64, detail: Option<String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn is_null_ptr(value: Option<NativePtr>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn win32_types() -> Win32Types {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn startup_info_type() -> ReturnType<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn process_information_type() -> ReturnType<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_ptr_slot() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_uint32() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn decode_ptr(slot: NativePtr) -> Option<NativePtr> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn decode_uint32(slot: NativePtr) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_startup_info() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn encode_startup_info(startup_info: NativePtr, fields: StartupInfoInput) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_process_info() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn decode_process_info(process_info: NativePtr) -> ProcessInfoOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn binding_context() -> Win32BindingContext {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn bindings() -> CurrentTokenProcessBindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn extend_win32_process_bindings<Extension>(create: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn load_win32_process_bindings() -> CurrentTokenProcessBindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn error_text(api: Win32ProcessBindings, win32_code: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn throw_last_error(api: Win32ProcessBindings, name: String, detail: Option<String>) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn throw_win32(api: Win32ProcessBindings, name: String, win32_code: f64, detail: Option<String>) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn quote_arg(argument: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn build_command_line(program: String, args: Vec<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn compare_windows_environment_keys(arg_0: (String, String), arg_1: (String, String)) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn encode_windows_environment(env: Readonly<std::collections::HashMap<String, String>>) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn free_native(pointer: Option<NativePtr>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_best_effort(api: Win32ProcessBindings, handle: Option<NativePtr>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn create_pipe(api: Win32ProcessBindings, owned: std::collections::HashSet<NativePtr>) -> PipePair {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_owned(api: Win32ProcessBindings, owned: std::collections::HashSet<NativePtr>, handle: NativePtr) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_all_owned(api: Win32ProcessBindings, owned: std::collections::HashSet<NativePtr>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn create_restricted_process(api: Win32ProcessBindings, options: RestrictedProcessSpawnOptions, command_line: String, creation_flags: f64, startup_info: NativePtr, process_info: NativePtr) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_piped_process(api: Win32ProcessBindings, options: RestrictedProcessSpawnOptions) -> SpawnedPipedProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub async fn drain_pipe(api: Win32ProcessBindings, handle: NativePtr) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn wait_for_process_exit(api: Win32ProcessBindings, process: NativePtr) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn create_kill_on_close_job(api: Win32ProcessBindings) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn inherited_standard_handles(api: Win32ProcessBindings, control_file_descriptor: Option<f64>) -> ProcessStandardHandles {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn descriptor_handle(api: Win32ProcessBindings, file_descriptor: f64, label: String) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn target_carrier_handles(api: CurrentTokenProcessBindings, descriptors: CurrentTokenStdioFileDescriptors) -> ProcessStandardHandles {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_job_process(api: Win32ProcessBindings, options: ProcessSpawnOptions, resolve_stdio: serde_json::Value, create_name: String, create: serde_json::Value) -> SpawnedJobProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_inherited_job_process(api: Win32ProcessBindings, options: RestrictedProcessSpawnOptions) -> SpawnedJobProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_current_token_job_process(api: CurrentTokenProcessBindings, options: CurrentTokenProcessSpawnOptions) -> SpawnedJobProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn probe_current_token_job_support(api: CurrentTokenProcessBindings) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn poll_process_exit(api: Win32ProcessBindings, process: NativePtr) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn is_job_empty(api: Win32ProcessBindings, job: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn terminate_job(api: Win32ProcessBindings, job: NativePtr, exit_code: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_handle_checked(api: Win32ProcessBindings, handle: NativePtr, detail: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/config.ts
pub fn resolve_config(config: Config) -> ResolvedConfig {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/config.ts
pub fn validate_config(config: Config) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/index.ts
pub fn ensure_sandbox_mode_fence(ctx: Context, owner: Agent) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/index.ts
pub fn child_environment(spec: TerminalBackendSpawnSpec, dialect: ShellDialect) -> std::collections::HashMap<String, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/index.ts
pub fn startup_timeout() -> TerminalError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/index.ts
pub async fn spawn_argv(ctx: Context, config: ResolvedConfig, policy: SandboxExecutionPolicy, signal: Option<AbortSignal>) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/index.ts
pub async fn startup_session(session: LocalPtySession, dialect: ShellDialect, timeout_ms: f64, signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/index.ts
pub async fn reject_after_startup_cleanup(error: serde_json::Value, cleanup: serde_json::Value) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/index.ts
impl BashTerminalBackend {
    pub fn new(ctx: Context, config: ResolvedConfig, spawn_terminal: serde_json::Value, create_session: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn spawn(&self, spec: TerminalBackendSpawnSpec) -> LocalPtySession {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal-bash/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/sanitize.ts
impl TerminalSanitizer {
    pub fn new(max_pending_bytes: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn push(&self, chunk: String) -> SanitizedChunk {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn normalize_text(&self, text: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enforce_pending_bound(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn discard_prefix(&self, chunk: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal-bash/src/sanitize.ts
pub fn normalize_terminal_text(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/session.ts
pub fn utf8_tail(text: String, max_bytes: f64) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal-bash/src/session.ts
impl BoundedTextBuffer {
    pub fn new(max_bytes: f64, max_lines: Option<f64>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn truncated(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_empty(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn advance(&self, units: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn consume(&self) -> TerminalSendRead {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal-bash/src/session.ts
impl LocalSendOperation {
    pub fn new(max_bytes: f64, started_at: f64, on_cancel: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn done(&self) -> TerminalSendResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settled(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_requested(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle(&self, wait_reason: TerminalWaitReason, session_status: TerminalSessionStatus, inherited_truncation: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_output(&self) -> TerminalSendRead {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_initial_foreground(&self, foreground: Option<SubprocessTerminalForeground>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accepts_stdin_wait(&self, pgid: f64, waiting: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal-bash/src/session.ts
impl LocalPtySession {
    pub fn new(terminal: SubprocessTerminalHandle, config: ResolvedConfig) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn initialize(&self, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start_send(&self, request: TerminalSendRequest) -> TerminalSendOperation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn begin_send(&self, operation: LocalSendOperation, request: TerminalSendRequest) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_readiness_evidence(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read(&self, request: TerminalReadRequest) -> TerminalReadResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn signal(&self, signal: TerminalSignal) -> TerminalSignalResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn status(&self) -> TerminalSessionStatus {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self, reason: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_data(&self, data: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn on_exit(&self, outcome: SubprocessOutcome) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_transport_failure(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append_output(&self, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schedule_poll(&self, operation: LocalSendOperation, delay_ms: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn poll_readiness(&self, operation: LocalSendOperation) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn drain_terminal_protocol(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn inspect_foreground_after_protocol(&self) -> Option<SubprocessTerminalForeground> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn protocol_state_changed(&self, emulator_writes: (), response_writes: ()) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn protocol_work_pending(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn queue_emulator_data(&self, data: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pump_emulator(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn finish_response_write(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_settled_active(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_emulator(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle_active(&self, wait_reason: TerminalWaitReason, retain_ownership: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop_polling(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop_readiness_polling(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear_active(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail_active(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn interrupt(&self, operation: LocalSendOperation) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn interrupt_once(&self, operation: LocalSendOperation) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close_once(&self, reason: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal/src/error.ts
impl TerminalError {
    pub fn new(message: String, code: TerminalErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal/src/error.ts
impl TerminalBackendCleanupError {
    pub fn new(spawn_error: serde_json::Value, cleanup_error: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal/src/index.ts
pub fn terminal_session_id(value: String) -> TerminalSessionId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal/src/index.ts
impl TerminalSessionService {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_backend(&self, backend: TerminalBackend) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list_backends(&self) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn spawn(&self, owner: Agent, request: TerminalSpawnRequest, signal: Option<AbortSignal>) -> TerminalSpawnResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn has_owner_activity(&self, owner: Agent) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start_send(&self, owner: Agent, id: TerminalSessionId, request: TerminalSendRequest) -> TerminalSendOperation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read(&self, owner: Agent, id: TerminalSessionId, request: TerminalReadRequest) -> TerminalReadResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal(&self, owner: Agent, id: TerminalSessionId, signal: TerminalSignal) -> TerminalSignalResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn kill(&self, owner: Agent, id: TerminalSessionId, reason: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self, owner: Agent) -> Vec<TerminalSessionSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_active(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_live_owner(&self, owner: Agent) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ensure_owner_cleanup(&self, owner: Agent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reserve_name(&self, owner: Agent, name: Option<String>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reserve_spawn(&self, owner: Agent) -> SpawnReservation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_pending_spawn(&self, pending: PendingSpawn) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn abort_pending_spawns(&self, owner: Option<Agent>, reason: TerminalError) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn expect_owned(&self, owner: Agent, id: TerminalSessionId) -> SessionRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, record: SessionRecord) -> TerminalSessionSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, record: SessionRecord, motd: String) -> TerminalSpawnResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, record: SessionRecord, motd: Option<String>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn abort_and_close(&self, owner: Option<Agent>, abort_reason: TerminalError, close_reason: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose_owned(&self, owner: Agent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose_all(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close_records(&self, records: Vec<SessionRecord>, reason: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/web/tool-web/src/fetch.ts
pub fn render_table_cell(content: String, index: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn is_table_heading_row(row: HTMLTableRowElement) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn table_border(cell: HTMLTableCellElement) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn parse_fetch_args(args: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn is_tag_boundary(char: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn find_raw_text_end(lower_html: String, name: String, from: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn exceeds_conversion_depth(html: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn render_body(body: WebFetchBody, max_input_chars: f64) -> RenderedBody {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn render_fetch_output(result: WebFetchResult, max_output_chars: f64) -> RenderedFetch {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn compute_fetch_output(result: WebFetchResult, max_output_chars: f64) -> RenderedFetch {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn format_fetch_output(result: WebFetchResult, max_output_chars: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn present_fetch_call(args: serde_json::Value) -> GenericCallView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn fetch_meta_from_value(value: WebFetchResult, max_output_chars: f64) -> JsonValue {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn fetch_meta_from_result(meta: serde_json::Value) -> Option<WebFetchMeta> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn present_fetch_result(args: serde_json::Value, result: ToolResult) -> Option<WebFetchResultView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/fetch.ts
pub fn apply_web_fetch_tool(ctx: Context, timeout_ms: f64, max_output_chars: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/index.ts
pub fn assert_positive_integer(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn parse_search_args(args: WebSearchArgs, max_queries: f64) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn source_label(url: String, title: Option<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn format_search_output(result: WebSearchResult) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn present_search_call(args: WebSearchArgs) -> GenericCallView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn project_source(source: WebSearchSource) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn model_source(source: WebSearchSource, summary_max_chars: f64) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn search_meta_from_value(value: WebSearchResult) -> JsonValue {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn is_web_source(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn search_meta_from_result(meta: serde_json::Value) -> Option<WebSearchMeta> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn present_search_result(args: WebSearchArgs, result: ToolResult) -> Option<WebSearchResultView> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub async fn run_search_queries(ctx: Context, queries: Vec<String>, max_results: f64, llm_provider: Option<String>, signal: AbortSignal) -> WebSearchResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn merge_search_results(queries: Vec<String>, results: Vec<WebSearchResult>, max_results: f64) -> WebSearchResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/tool-web/src/search.ts
pub fn apply_web_search_tool(ctx: Context, max_results: f64, max_queries: f64, summary_max_chars: f64, timeout_ms: f64, fetch_enabled: bool) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/fetch.ts
impl DeepSeekFetchApiProvider {
    pub fn new(resolve_options: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn available(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fetch(&self, request: WebFetchRequest, signal: Option<AbortSignal>) -> WebFetchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn latest_user_question(session: Option<Session>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn resolve_target(ctx: Context, capability: Capability, own: serde_json::Value, llm_provider: Option<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn is_candidate(candidate: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn unresolved(capability: Capability, candidate: DeepSeekAuthUnresolved) -> DeepSeekWebAuthSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn misconfigured(capability: Capability, kind: DeepSeekAuthKind, error: serde_json::Value) -> DeepSeekWebAuthSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn misconfigured_deployment(capability: Capability, error: serde_json::Value) -> DeepSeekWebAuthSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn unresolved_source(capability: Capability, destination: String, error: serde_json::Value, recovery: String) -> DeepSeekWebAuthSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn missing_message(capability: Capability, rule: Rule, key_ref: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn error_message(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn non_empty(value: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/index.ts
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/search.ts
pub fn map_search_response(response: serde_json::Value) -> WebSearchResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/search.ts
impl DeepSeekSearchApiProvider {
    pub fn new(resolve_options: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn available(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn search(&self, request: WebSearchRequest, signal: Option<AbortSignal>) -> WebSearchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_request_slot(&self, limit: f64, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/web/web-deepseek-api/src/search.ts
pub fn abortable_delay(ms: f64, signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/search.ts
pub fn bounded_question(question: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/search.ts
pub fn is_positive_integer(value: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn has_deep_seek_web_credential(auth: DeepSeekWebAuth) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub async fn is_deep_seek_web_auth_ready(auth: DeepSeekWebAuth) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn is_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn invalid_response() -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub async fn dispatch_deep_seek_web<T>(options: DeepSeekWebAuth, request: DeepSeekWebRequest<T>, signal: Option<AbortSignal>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn request_signal(signal: Option<AbortSignal>, revoked: Option<AbortSignal>) -> Option<AbortSignal> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn credential_withdrawn_error(kind: DeepSeekAuthKind, cause: serde_json::Value) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn account_rejected_error(message: String) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn search_endpoint_error(options: DeepSeekWebGuidance, endpoint: String, message: String, cause: Option<serde_json::Value>) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub async fn authorize(auth: DeepSeekWebAuth, signal: Option<AbortSignal>) -> DeepSeekAuthorization {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub async fn resolve_credential<T>(resolve: serde_json::Value, signal: Option<AbortSignal>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn abortable<T>(operation: T, signal: Option<AbortSignal>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn throw_if_search_aborted(signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn search_aborted(signal: Option<AbortSignal>, fallback: Option<serde_json::Value>) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-deepseek-api/src/transport.ts
pub fn is_abort_error(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/index.ts
pub fn assert_positive_finite(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/index.ts
pub fn assert_timeout_ms(value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/index.ts
pub fn assert_non_negative_integer(name: String, value: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/policy.ts
pub fn parse_fetch_url(input: String) -> URL {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/policy.ts
pub fn validate_fetch_url(input: String) -> URL {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/policy.ts
pub fn is_same_origin(a: URL, b: URL) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/policy.ts
pub fn classify_content_type(content_type: Option<String>) -> Option<FetchableKind> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/policy.ts
pub fn parse_charset(content_type: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/policy.ts
pub fn decoder_for_charset(charset: Option<String>) -> TextDecoder {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/policy.ts
pub fn is_utf8_label(label: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/provider.ts
impl HttpFetchProvider {
    pub fn new(limits: HttpFetchLimits) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn available(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn fetch(&self, request: WebFetchRequest, signal: Option<AbortSignal>) -> WebFetchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn follow_and_read(&self, initial_url: String, signal: AbortSignal) -> WebFetchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn request_once(&self, url: URL, signal: AbortSignal) -> Response {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_body(&self, response: Response, final_url: URL, signal: AbortSignal) -> WebFetchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_capped(&self, response: Response, signal: AbortSignal) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/web/web-fetch-http/src/provider.ts
pub fn is_redirect_status(status: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/provider.ts
pub fn resolve_redirect(location: String, base: URL) -> URL {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/provider.ts
pub fn translate_abort_or_network(error: serde_json::Value, signal: AbortSignal) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
pub fn classify_transport_failure(error: serde_json::Value) -> TransportFailure {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
pub fn innermost_cause(error: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
pub fn system_code_of(error: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
pub fn attempts_detail(attempts: Vec<serde_json::Value>, fallback: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
pub fn message_of(error: serde_json::Value, fallback: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-fetch-http/src/transport-failure.ts
pub fn bounded(detail: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/index.ts
pub fn resolve_options(ctx: Context, config: serde_json::Value) -> SearchOptions {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/index.ts
pub async fn search_configured(ctx: Context, options: SearchOptions, route: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn citation_snippets(blocks: Vec<ContentBlock>) -> std::collections::HashMap<String, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn map_anthropic_response(response: AnthropicResponse) -> WebSearchResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
impl DeepSeekSearchProvider {
    pub fn new(resolve_options: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn available(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn search(&self, request: WebSearchRequest, signal: Option<AbortSignal>) -> WebSearchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn auth_headers(&self, options: DeepSeekSearchProviderOptions, endpoint: String, signal: Option<AbortSignal>) -> SearchAuth {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub async fn resolve_credential<T>(resolve: serde_json::Value, signal: Option<AbortSignal>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn request_signal(signal: Option<AbortSignal>, revoked: Option<AbortSignal>) -> Option<AbortSignal> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn account_signed_out_error(cause: serde_json::Value) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn account_rejected_error(message: String) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn search_endpoint_error(endpoint: String, message: String, cause: Option<serde_json::Value>) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn abortable<T>(operation: T, signal: Option<AbortSignal>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn throw_if_search_aborted(signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn search_aborted(signal: Option<AbortSignal>, fallback: Option<serde_json::Value>) -> WebError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn is_abort_error(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn dispatchable(base_url: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web-search-deepseek/src/provider.ts
pub fn is_positive_integer(value: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web/src/index.ts
impl WebRuntime {
    pub fn new(ctx: Context, config: WebRuntimeConfig) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_search_provider(&self, provider: WebSearchProvider) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_fetch_provider(&self, provider: WebFetchProvider) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_provider(&self, store: std::collections::HashMap<String, P>, provider: P) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list_providers(&self) -> WebProviderList {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn emit_providers_changed(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn warn_listener_failure(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn search(&self, request: WebSearchRequest, signal: Option<AbortSignal>) -> WebSearchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn search_ready(&self, llm_provider: Option<String>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn select_search_provider(&self, llm_provider: Option<String>) -> WebSearchProvider {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn fetch(&self, request: WebFetchRequest, signal: Option<AbortSignal>) -> WebFetchResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn fetch_ready(&self, llm_provider: Option<String>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn select_fetch_provider(&self) -> WebFetchProvider {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/web/web/src/index.ts
pub fn provider_info(provider: serde_json::Value) -> WebProviderInfo {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web/src/index.ts
pub async fn selected_provider_ready(select: serde_json::Value, llm_provider: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web/src/index.ts
pub fn resolve_provider<P>(selection: Selection<P>) -> P {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web/src/index.ts
pub fn cap_sources(result: WebSearchResult, max_results: Option<f64>) -> WebSearchResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/web/web/src/types.ts
impl WebError {

}

