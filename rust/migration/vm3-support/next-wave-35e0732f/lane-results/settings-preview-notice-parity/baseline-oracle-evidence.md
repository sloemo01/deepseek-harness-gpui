# Baseline oracle/Rust static evidence

baseline_commit=35e0732f798433ab78dca08c0698d51e4ce99731
oracle_checkout=/Users/devin/repos/deepseek-harness
rust_checkout=/Users/devin/dsh-main-35e0

## Oracle native-shell registration gate
    84	export function apply(ctx: ClientContext, config: SyncedConfig<ModelsConfig>): void {
    85	  const nativeShell = 'dshDesktop' in globalThis
    86	  // Whether the official-DeepSeek step opens on its own; the native shell owns its own onboarding.
    87	  const automatic: ObservableSnapshot<boolean> = {
    88	    getSnapshot: () => !nativeShell && (config.credentialOnboarding.get() ?? ABSENT_CREDENTIAL_ONBOARDING),
    89	    subscribe: listener => config.credentialOnboarding.subscribe(listener),
    90	  }
   143	  ctx.slots.inject('settings.section', () => ctx.slots.register({
   144	    name: 'settings.section',
   145	    id: 'models',
   146	    order: 10,
   147	    label: () => t('nav'),
   148	    inject: injected,
   149	    children: {
   150	      'settings.models.provider-card': { kind: 'keyed', scope: 'root' },
   151	      'settings.models.footer': { kind: 'list', scope: 'root' },
   152	    },
   153	  }, ModelsSection))
   154	  if (!nativeShell) ctx.slots.inject('settings.onboarding', () => ctx.slots.register({
   155	    name: 'settings.onboarding',
   156	    id: 'welcome-notice',
   157	    order: -100,
   158	    inject: welcomeInjected,
   159	  }, WelcomeNotice))
   160	  ctx.slots.inject('settings.onboarding', () => ctx.slots.register({
   161	    name: 'settings.onboarding',
   162	    id: 'deepseek-official',
   163	    children: { 'settings.models.sign-in': { kind: 'single', scope: 'root' } },
   164	    order: 0,
   165	    inject: deepSeekOnboardingInjected,
   166	  }, DeepSeekOnboardingDialog))

## Oracle automatic credential behavior
    61	export function DeepSeekOnboardingDialog(props: DeepSeekOnboardingDialogProps): ReactNode {
    62	  const { complete, controller, useModels, useAutomatic, operations, schema, t, renderSlot, explicit = false } = props
    63	  const [apiKey, setApiKey] = useState(explicit)
    64	  const automaticOnMount = useAutomatic(value => value)
    65	  const [automatic] = useState(automaticOnMount)
    66	  const state = useModels(snapshot => snapshot)
    67	  const readiness = onboardingReadiness(state)
    68	
    69	  useEffect(() => {
    70	    if ((automatic || explicit) && state.status === 'idle') void controller.load()
    71	  }, [controller, state.status, automatic, explicit])
    72	
    73	  useEffect(() => {
    74	    if (
    75	      (!automatic && !explicit)
    76	      || readiness.kind === 'adapter-absent'
    77	      || (!explicit && readiness.kind === 'provider-ready')
    78	      || readiness.kind === 'unavailable'
    79	    ) complete()
    80	  }, [complete, readiness.kind, explicit, automatic])
    81	
    82	  if (!automatic && !explicit) return null
    83	

## Oracle settings onboarding panel interaction
   145	  const onboardingActive = useSessions((state) => {
   146	    const main = Object.values(state.byId)
   147	      .find(session => (session.retainedBy.mainView ?? 0) > 0)
   148	    return state.phase === 'ready' && (main === undefined || main.blank)
   149	  })
   150	  const onboardingStep = requestedOnboarding !== undefined
   151	    ? onboardingSteps.find(step => step.id === requestedOnboarding)
   152	    : onboardingActive
   153	      ? onboardingSteps.find(step => !completedOnboarding.has(step.id))
   154	      : undefined
   155	
   156	  useEffect(() => {
   157	    if (onboardingActive) return
   158	    setCompletedOnboarding(new Set())
   159	  }, [onboardingActive])
   160	
   161	  const onboardingStepSeen = useRef(onboardingStep)
   162	  // An onboarding step owns the viewport and marks `#root` inert. The panel portals
   163	  // beside `#root`, outside that mark, so a step that appears while the panel is open
   164	  // takes the panel down rather than leaving it focusable behind the onboarding mask.
   165	  useEffect(() => {
   166	    const appeared = onboardingStepSeen.current === undefined && onboardingStep !== undefined
   167	    onboardingStepSeen.current = onboardingStep
   168	    if (appeared && open) close()
   169	  }, [onboardingStep, open, close])
   273	      {/* Dialog chrome and `#root` inert ownership live inside each step's
   274	          visible branch. A step still deciding (private facts loading)
   275	          renders null, so nothing paints or blocks while it decides. */}
   276	      {onboardingStep !== undefined && renderSlot('settings.onboarding', {
   277	        stepId: onboardingStep.id,
   278	        explicit: requestedOnboarding !== undefined,
   279	        complete: () => { completeOnboardingStep(onboardingStep.id) },
   280	        openSection,
   281	      }, { only: onboardingStep.id })}

## Oracle preview notice modal behavior (web-only)
    29	/**
    30	 * Render the current notice until its exact copy version is acknowledged.
    31	 * @param props - settings-shell owner state and welcome dependencies.
    32	 * @returns the welcome modal or null while the step decides not to show.
    33	 */
    34	export function WelcomeNotice(props: WelcomeNoticeProps): ReactNode {
    35	  const { complete, controller, useWelcome, t } = props
    36	  const state = useWelcome(snapshot => snapshot)
    37	  const finished = useRef(false)
    38	  const finish = useCallback((): void => {
    39	    if (finished.current) return
    40	    finished.current = true
    41	    complete()
    42	  }, [complete])
    43	
    44	  useEffect(() => {
    45	    if (state.status === 'idle') void controller.load()
    46	  }, [controller, state.status])
    47	
    48	  useEffect(() => {
    49	    if (state.acknowledged) finish()
    50	  }, [finish, state.acknowledged])
    51	
    52	  if (state.status === 'idle' || state.status === 'loading' || state.acknowledged) return null
    53	
    54	  const acknowledge = async (): Promise<void> => {
    55	    if (await controller.acknowledge()) finish()
    56	  }
    57	  const paragraphs = t('welcomeBody').split('\n\n')
    58	
    59	  return (
    60	    <OnboardingModal title={t('welcomeTitle')} focusTitle>
    61	      <div className={css.copy}>
    62	        {paragraphs.map(paragraph => <p key={paragraph}>{paragraph}</p>)}
    63	      </div>
    64	      {state.error === null ? null : <p className={css.error} role="alert">{t('welcomeError')}</p>}
    65	      <div className={css.actions}>
    66	        <Button
    67	          variant="primary"
    68	          className={css.primary}
    69	          disabled={state.status === 'saving'}
    70	          onClick={() => { void acknowledge() }}
    71	        >
    72	          {t('welcomeContinue')}
    73	        </Button>
    74	      </div>
    75	    </OnboardingModal>
    76	  )

## Rust baseline obsolete registration and automatic behavior
  3311	        let (terminal_roster_sender, terminal_roster_receiver) = mpsc::channel();
  3312	        let mut settings_onboarding_registry =
  3313	            settings_shell::SettingsOnboardingRegistry::default();
  3314	        settings_onboarding_registry.register("welcome-notice", -100);
  3315	        settings_onboarding_registry.register("deepseek-official", 0);
  3316	        let onboarding_use_api_key = Rc::new(RefCell::new(None));
  5169	    fn credential_onboarding_automatic(&self) -> bool {
  5170	        self.setting("ui-settings-models", "credentialOnboarding")
  5171	            .and_then(Value::as_bool)
  5172	            .unwrap_or(true)
  5173	    }
  5174	
  5175	    fn mount_settings_onboarding(
  5176	        &mut self,
  5177	        id: &str,
  5178	        explicit: bool,
  5179	        window: &mut Window,
  5180	        cx: &mut Context<Self>,
  5181	    ) -> Option<SettingsOnboardingMount> {
  5182	        match id {
  5183	            "welcome-notice" => {
  5184	                let host = Rc::new(NativeWelcomeNoticeHost {
  5185	                    bridge: self.host_bridge.clone(),
  5186	                    events: self.host_events.clone(),
  5187	                });
  5188	                let entity = cx.new(|cx| WelcomeNotice::new(host, cx));
  5189	                let subscription = cx.subscribe(&entity, |this, _, _: &OnboardingComplete, cx| {
  5190	                    this.complete_settings_onboarding("welcome-notice", cx);
  5191	                });
  5192	                Some(SettingsOnboardingMount::Welcome {
  5193	                    entity,
  5194	                    _subscription: subscription,
  5195	                })
  5196	            }
  5197	            "deepseek-official" => {
  5198	                let host = Rc::new(NativeCredentialOnboardingHost {
  5199	                    bridge: self.host_bridge.clone(),
  5200	                    store: self.models_store.clone(),
  5201	                    account: self.account_ui.clone(),
  5202	                    use_api_key: self.onboarding_use_api_key.clone(),
  5203	                });
  5204	                let automatic = !explicit && self.credential_onboarding_automatic();
  5205	                let entity = cx
  5206	                    .new(|cx| DeepSeekOnboardingDialog::new(host, automatic, explicit, window, cx));
  5207	                let subscription = cx.subscribe(&entity, |this, _, _: &OnboardingComplete, cx| {
  5208	                    this.complete_settings_onboarding("deepseek-official", cx);
  5209	                });
  5210	                Some(SettingsOnboardingMount::DeepSeek {
  5211	                    entity,
  5212	                    _subscription: subscription,
  5213	                })
  5214	            }
  5215	            _ => None,

## Rust baseline welcome mount/render placement
 12535	        if self.settings_state.open {
 12536	            let rows = self.settings_rows(cx);
 12537	            self.settings_panel_focus.sync_rows(&rows, cx);
 12538	            let active = self
 12539	                .settings_state
 12540	                .resolved_active(rows.as_slice())
 12541	                .map(str::to_owned);
 12542	            let initial_focus = self
 12543	                .settings_panel_focus
 12544	                .initial_focus(active.as_deref())
 12545	                .clone();
 12546	            let body = self.settings_section_body(active.as_deref(), window, cx);
 12547	            let settings_sections = self.settings_sections.clone();
 12548	            let focus_panel = self.settings_focus_pending;
 12549	            if focus_panel && self.settings_previous_focus.is_none() {
 12550	                self.settings_previous_focus = window.focused(cx);
 12551	            }
 12552	            self.settings_focus_pending = false;
 12553	            root = root.child(render_settings_panel(
 12554	                &self.settings_sections,
 12555	                &rows,
 12556	                active.as_deref(),
 12557	                Some(&self.settings_document),
 12558	                &self.settings_nav_scroll,
 12559	                &self.settings_options_scroll,
 12560	                body,
 12561	                f32::from(window.viewport_size().width),
 12562	                f32::from(window.viewport_size().height),
 12563	                window.is_fullscreen(),
 12564	                &self.settings_panel_focus,
 12565	                cx.global::<Catalog>().locale(),
 12566	                &self.settings_dispatch,
 12567	                cx,
 12568	            ));
 12569	            if focus_panel {
 12570	                initial_focus.focus(window);
 12571	            }
 12572	        }
 12573	        if let Some(mount) = &self.onboarding_mount {
 12574	            match mount {
 12575	                SettingsOnboardingMount::Welcome { entity, .. } => {
 12576	                    root = root.child(entity.clone());
 12577	                }
 12578	                SettingsOnboardingMount::DeepSeek { entity, .. } => {
 12579	                    root = root.child(entity.clone());
 12580	                }
 12581	            }
 12582	        }

## Oracle General row orders
permission -20: packages/client/ui-permission-presets/src/client/index.ts:169-174
language 0: packages/client/locale/src/client/index.ts:622-628
appearance 10: packages/client/ui-theme/src/client/index.ts:630-637
font-size 11: packages/client/ui-theme/src/client/index.ts:639-646
developer-tools 15: packages/client/ui-settings-general/src/client/index.ts:86-92
shortcuts 16: packages/client/ui-shortcuts/src/client/index.ts:42-45
action-cards 40: packages/client/ui-action-cards/src/client/mount.ts:58-62
session-log 90: packages/client/ui-settings-session-log/src/client/index.ts:36-38
desktop-update-channel 95: packages/client/ui-settings-general/src/client/index.ts:114-118
current-version 100: packages/client/ui-settings-general/src/client/index.ts:102-104

## Rust baseline General row construction order evidence
 10859	        col = col
 10860	            .child(self.settings_row(
 10861	                language_title,
 10862	                None,
 10863	                Some(language_control.into_any_element()),
 10864	                cx,
 10865	            ))
 10866	            .child(self.appearance_row.clone())
 10867	            .child(self.font_settings_group.clone());
 10868	
 10932	        col = col.child(shortcut_row);
 10933	
 10934	        let permission_unavailable =
 10935	            self.settings_descriptor_ready && !self.settings_values.contains_key("permission");
 10936	        if !permission_unavailable {
 10937	            col = col.child(self.permission_picker.clone());
 10938	            let mut permission_error = self
 10939	                .permission_descriptor_error
 10940	                .clone()
 10941	                .or_else(|| self.permission_directory.failure().cloned())
 10942	                .or_else(|| self.permission_error.clone());
 10943	            if permission_error.is_none()
Observation: permission row is appended after shortcuts in source/render order, despite oracle order -20 before language order 0.
