            let _ = runtime_entity.update(cx, |runtime, cx| {
                if !runtime.owns_session_generation(generation) {
                    return;
                }
                let failure = match outcome {
                    Ok(Ok(value)) if value.accepted => None,
                    Ok(Ok(_)) => Some("Host did not accept turn cancellation".to_owned()),
                    Ok(Err(error)) => Some(error.to_string()),
                    Err(_) => Some("Host cancellation ended without a result".to_owned()),
                };
                if let Some(failure) = failure {
                    stop_trace(format!("session.cancel failed: {failure}"));
                    runtime.error = Some(failure);
                    cx.notify();
                } else {
                    stop_trace("session.cancel accepted");
                }
            });
        })
        .detach();
    }

    fn stop_composer(&mut self, cx: &mut Context<Self>) {
        let generation = self.runtime.read(cx).session_generation;
        stop_trace(format!(
            "composer Stop event received generation={generation}"
        ));
        self.cancel_active_session(generation, cx);
    }

    fn retry_composer_continuation(&mut self, _cx: &mut Context<Self>) {
        // Exact retry is owned by the input object model's empty submission path.
        // Until that shell is installed the native bar does not advertise retry
        // (`retry_available` remains false), so this event is unreachable.
    }

    fn toggle_composer_command_menu(&mut self, cx: &mut Context<Self>) {
        let draft = self.composer_draft_text(cx);
        if let Some(hit) = detect_trigger(
            &draft,
            draft.len(),
            TriggerGuard {
                tier: GuardTier::Plain,
            },
        ) {
            let key = (hit.span.start, hit.query.clone());
            if self.command_menu_dismissed.as_ref() == Some(&key) {
                self.command_menu_dismissed = None;
            } else {
                self.command_menu_dismissed = Some(key);
            }
