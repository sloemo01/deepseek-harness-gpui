                                    .t(ns::CONVERSATION, "command.attachmentsUnsupported")
                                    .to_string();
                                this.runtime.update(cx, |runtime, cx| {
                                    runtime.error = Some(text);
                                    cx.notify();
                                });
                                return;
                            }
                            this.execute_command_line(format!("/{}", command.name), true, cx);
                            return;
                        }
                    }
                    this.submit_composer_admission(draft.clone(), *mode, cx);
                }
                InputBarEvent::SteerQueue => this.steer_composer_queue(cx),
                InputBarEvent::UploadsHeld(text) => {
                    let text = text.to_string();
                    this.runtime.update(cx, |runtime, cx| {
                        runtime.error = Some(text);
                        cx.notify();
                    });
                }
                InputBarEvent::Stop => this.stop_composer(cx),
                InputBarEvent::RetryContinuation => this.retry_composer_continuation(cx),
                InputBarEvent::ToggleCommandMenu => {
                    let focus = this.composer.read(cx).editor().read(cx).focus_handle(cx);
                    window.focus(&focus);
                    this.toggle_composer_command_menu(cx);
                }
                InputBarEvent::CommandMenuKey(key) => {
                    this.handle_command_menu_key(key, cx);
                }
                InputBarEvent::Escape(escape) => {
                    let key_event = KeyDownEvent {
                        keystroke: gpui::Keystroke {
