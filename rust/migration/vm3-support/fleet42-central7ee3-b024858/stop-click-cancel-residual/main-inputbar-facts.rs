            continuable_subagent,
            plan_active,
            has_goal,
            command_menu_open: slash_trigger_open || reference_trigger_open,
            enter_claimed: (slash_trigger_open
                && !self.command_menu_candidates.borrow().is_empty()
                && self.command_menu_highlight < self.command_menu_candidates.borrow().len())
                || self.reference_menu.borrow().as_ref().is_some_and(|menu| {
                    !menu.loading
                        && !menu.rows.is_empty()
                        && self.reference_menu_highlight < menu.rows.len()
                }),
            busy_enter: busy_enter_preference(self.setting("ui-conversation", "busyEnter")),
            workspace_trigger_available: true,
            workspace_picker_open: self.workspace_picker_open,
            prompt_denied: false,
            cancel_denied: false,
            upload_denied: self.composer_upload_denied,
            file_intake_available: session_present && self.composer_controller.is_some(),
            uploads_pending,
            uploads_held_text: uploads_held_text.into(),
            notice: None,
            toast: None,
            owner_placeholder: Some(cx.t(ns::CONVERSATION, placeholder_key)),
            session_present,
            column_width: column,
            user_width: None,
            activity_expanded: false,
            context_pressure: projections.context_pressure,
            context_breakdown: projections.context_breakdown,
        };
        let composer_decision = derive_input_bar(&facts);
        if composer_decision.editable {
            let key = self
                .runtime
                .read(cx)
