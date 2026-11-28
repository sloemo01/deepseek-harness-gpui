# Post-fix static evidence

worktree=/Users/devin/dsh9-lane-settings-preview-notice-parity
baseline_commit=35e0732f798433ab78dca08c0698d51e4ce99731
oracle_checkout=/Users/devin/repos/deepseek-harness

## Native onboarding roster and explicit-only DeepSeek behavior
### /Users/devin/dsh9-lane-settings-preview-notice-parity/rust/apps/dsh-gpui/src/main.rs:2642-2652
2642|/// Native settings onboarding contributions, mirroring the oracle's native
2643|/// composition: the browser-only Preview Notice is absent, while the official
2644|/// DeepSeek step remains explicit-only at slot order zero.
2645|fn register_product_settings_onboarding_steps(
2646|    registry: &mut settings_shell::SettingsOnboardingRegistry,
2647|) {
2648|    registry.register("deepseek-official", 0);
2649|}
2650|
2651|impl HarnessShell {
2652|    fn new(
### /Users/devin/dsh9-lane-settings-preview-notice-parity/rust/apps/dsh-gpui/src/main.rs:3278-3282
3278|        let mut settings_onboarding_registry =
3279|            settings_shell::SettingsOnboardingRegistry::default();
3280|        register_product_settings_onboarding_steps(&mut settings_onboarding_registry);
3281|        let onboarding_use_api_key = Rc::new(RefCell::new(None));
3282|        let plugin_manager_surface = cx.new(|cx| {
### /Users/devin/dsh9-lane-settings-preview-notice-parity/rust/apps/dsh-gpui/src/main.rs:5127-5168
5127|                {
5128|                    self.complete_settings_onboarding("deepseek-official", cx);
5129|                }
5130|            }
5131|        }
5132|        cx.notify();
5133|    }
5134|
5135|    fn credential_onboarding_automatic(&self) -> bool {
5136|        // `ui-settings-models` forces automatic credential onboarding off whenever
5137|        // the native shell owns onboarding (`'dshDesktop' in globalThis` in the
5138|        // oracle). GPUI is that native shell, regardless of the browser-facing
5139|        // configuration value.
5140|        false
5141|    }
5142|
5143|    fn mount_settings_onboarding(
5144|        &mut self,
5145|        id: &str,
5146|        explicit: bool,
5147|        window: &mut Window,
5148|        cx: &mut Context<Self>,
5149|    ) -> Option<SettingsOnboardingMount> {
5150|        match id {
5151|            "deepseek-official" => {
5152|                let host = Rc::new(NativeCredentialOnboardingHost {
5153|                    bridge: self.host_bridge.clone(),
5154|                    store: self.models_store.clone(),
5155|                    account: self.account_ui.clone(),
5156|                    use_api_key: self.onboarding_use_api_key.clone(),
5157|                });
5158|                let automatic = !explicit && self.credential_onboarding_automatic();
5159|                let entity = cx
5160|                    .new(|cx| DeepSeekOnboardingDialog::new(host, automatic, explicit, window, cx));
5161|                let subscription = cx.subscribe(&entity, |this, _, _: &OnboardingComplete, cx| {
5162|                    this.complete_settings_onboarding("deepseek-official", cx);
5163|                });
5164|                Some(SettingsOnboardingMount::DeepSeek {
5165|                    entity,
5166|                    _subscription: subscription,
5167|                })
5168|            }

## Regression test for native onboarding roster
### /Users/devin/dsh9-lane-settings-preview-notice-parity/rust/apps/dsh-gpui/src/main.rs:12554-12572
12554|        );
12555|        assert_eq!(
12556|            rows.iter().map(|row| row.order).collect::<Vec<_>>(),
12557|            [0, 10, 15, 20]
12558|        );
12559|    }
12560|
12561|    #[test]
12562|    fn native_onboarding_roster_omits_the_web_only_preview_notice() {
12563|        let mut registry = settings_shell::SettingsOnboardingRegistry::default();
12564|        register_product_settings_onboarding_steps(&mut registry);
12565|        assert_eq!(
12566|            registry
12567|                .steps()
12568|                .iter()
12569|                .map(|step| (step.id.as_str(), step.order))
12570|                .collect::<Vec<_>>(),
12571|            vec![("deepseek-official", 0)]
12572|        );

## General permission row order fix
### /Users/devin/dsh9-lane-settings-preview-notice-parity/rust/apps/dsh-gpui/src/main.rs:10686-10734
10686|        if self.settings_error.is_some() {
10687|            col = col.child(
10688|                div()
10689|                    .py(px(8.0))
10690|                    .text_size(px(13.0))
10691|                    .text_color(p.alias_state_error_primary)
10692|                    .child(cx.t(ns::COMMON, "load.failed")),
10693|            );
10694|        }
10695|
10696|        let permission_unavailable =
10697|            self.settings_descriptor_ready && !self.settings_values.contains_key("permission");
10698|        if !permission_unavailable {
10699|            col = col.child(self.permission_picker.clone());
10700|            let mut permission_error = self
10701|                .permission_descriptor_error
10702|                .clone()
10703|                .or_else(|| self.permission_directory.failure().cloned())
10704|                .or_else(|| self.permission_error.clone());
10705|            if permission_error.is_none()
10706|                && let Some(catalog) = self.permission_directory.value()
10707|            {
10708|                let configured = self
10709|                    .setting("permission", "defaultPreset")
10710|                    .and_then(Value::as_str);
10711|                let revision = self
10712|                    .settings_values
10713|                    .get("permission")
10714|                    .and_then(|namespace| namespace.get("revision"))
10715|                    .and_then(Value::as_u64)
10716|                    .unwrap_or(0);
10717|                if catalog
10718|                    .default_choices(configured, revision, self.settings_writable)
10719|                    .is_err()
10720|                {
10721|                    permission_error =
10722|                        Some("permission catalog does not advertise its current default".into());
10723|                }
10724|            }
10725|            if let Some(error) = permission_error {
10726|                col = col.child(
10727|                    div()
10728|                        .py(px(6.0))
10729|                        .text_size(px(12.0))
10730|                        .line_height(px(18.0))
10731|                        .text_color(p.alias_label_tertiary)
10732|                        .child(Self::bounded_text(&error, 240)),
10733|                );
10734|            }

## Models card/section visual fidelity fixes
### /Users/devin/dsh9-lane-settings-preview-notice-parity/rust/apps/dsh-gpui/src/models_settings.rs:2480-2505
2480|
2481|        let mut body = div()
2482|            .relative()
2483|            .flex()
2484|            .flex_col()
2485|            .gap(px(24.))
2486|            .max_w(px(720.))
2487|            .w_full()
2488|            .child(
2489|                div()
2490|                    .flex()
2491|                    .flex_col()
2492|                    .gap(px(4.))
2493|                    .child(
2494|                        div()
2495|                            .text_size(px(16.))
2496|                            .line_height(px(24.))
2497|                            .font_weight(gpui::FontWeight::MEDIUM)
2498|                            .text_color(p.alias_label_primary)
2499|                            .child(copy.text("title")),
2500|                    )
2501|                    .child(hint(copy.text("intro"), cx)),
2502|            );
2503|        if !self.state.writable {
2504|            body = body.child(hint(copy.text("readOnly"), cx));
2505|        }
### /Users/devin/dsh9-lane-settings-preview-notice-parity/rust/apps/dsh-gpui/src/models_settings.rs:2520-2574
2520|        // catalog is: rows past the budget are retained only in the redacted
2521|        // Host projection, never as per-frame GPUI elements.
2522|        const PROVIDER_ROW_BUDGET: usize = 64;
2523|        let configured_total = configured.len();
2524|        let mut list = div().flex().flex_col().gap(px(12.)).w_full();
2525|        for row in configured.into_iter().take(PROVIDER_ROW_BUDGET) {
2526|            let target = target_of(&row);
2527|            let namespace = self.state.namespaces.get(&target.settings_ns).cloned();
2528|            let is_setup = needs_setup(&row, any_usable)
2529|                && !self
2530|                    .dismissed_setup
2531|                    .contains(&row.entry.declaration.provider);
2532|            let open = !self.add_open
2533|                && self.editing.as_ref().is_some_and(|editing| {
2534|                    editing.identity.provider == row.entry.declaration.provider
2535|                });
2536|            let mut card = div()
2537|                .flex()
2538|                .flex_col()
2539|                .gap(px(16.))
2540|                .w_full()
2541|                .rounded(px(radius::XL))
2542|                .border(px(0.5))
2543|                .border_color(p.alias_border_l4)
2544|                .bg(p.alias_bg_layer_2)
2545|                .px(px(14.))
2546|                .py(px(12.));
2547|            if !is_setup {
2548|                let mut head = div().flex().items_center().justify_between().gap(px(10.));
2549|                let mut identity_row = div().flex().items_center().gap(px(8.)).min_w_0().child(
2550|                    div()
2551|                        .text_size(px(14.))
2552|                        .line_height(px(22.))
2553|                        .font_weight(gpui::FontWeight::MEDIUM)
2554|                        .text_color(p.alias_label_primary)
2555|                        .child(row.entry.declaration.display_name.clone()),
2556|                );
2557|                if row.entry.declaration.declared == Some(true) {
2558|                    identity_row = identity_row.child(
2559|                        div()
2560|                            .px(px(6.))
2561|                            .py(px(1.))
2562|                            .rounded(px(radius::XS))
2563|                            .border(px(0.5))
2564|                            .border_color(p.alias_border_l3)
2565|                            .text_size(px(11.))
2566|                            .line_height(px(16.))
2567|                            .text_color(p.alias_label_secondary)
2568|                            .child(copy.text("customTag")),
2569|                    );
2570|                }
2571|                if row.entry.declaration.provider == ACCOUNT {
2572|                    identity_row = identity_row.child(
2573|                        div()
2574|                            .flex()

## Interpretation

- Before: `welcome-notice` was registered at order -100, mounted as a blocking native GPUI `WelcomeNotice`, and automatic credential onboarding defaulted to true.
- Oracle: `ui-settings-models/src/client/index.ts` omits `welcome-notice` whenever `'dshDesktop' in globalThis`; automatic credential onboarding is likewise forced false in the native shell. GPUI is the native shell.
- After: only `deepseek-official` is registered, and `credential_onboarding_automatic()` returns false. Explicit reopening still passes `explicit=true` and remains supported.
- Before: General appended the permission contribution after shortcuts despite oracle slot order permission=-20, language=0, appearance=10, font=11, developer tools=15, shortcuts=16.
- After: the permission block is constructed before language, matching ascending oracle order.
- Before: Models cards used 14px section gap, unbounded width, 10px row gap, LG radius, border-l2/module fill, and 10px vertical card padding.
- After: the GPUI values copy the oracle `ModelsSection.module.css` rowCard/section values: 24px section gap, 720px maximum, 12px row gap, XL radius, border-l4/layer-2 material, 14x12px padding, and 16px internal card rhythm.
