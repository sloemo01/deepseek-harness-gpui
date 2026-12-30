//! What a server's page does while it stays open: taking in a save, and the
//! connection test that can be stopped and ends by itself.

use std::time::Duration;

use futures::future::{Either, select};
use gpui::Context;
use serde_json::json;

use super::controller::{Controller, Probe, ProbeReply, message};
use crate::transport;

/// The plugin process gives a test ten seconds and then closes what it started.
/// This is how long the page waits for that answer at most.
const PROBE_DEADLINE: Duration = Duration::from_secs(45);

impl Controller {
    /// The Host stored the form. The list is read anew, so that what fills the
    /// page is from after the write, also when only a secret's value changed.
    pub(super) fn saved(&mut self, cx: &mut Context<Self>) {
        let Some((id, name)) = self.saving_for.take() else {
            return;
        };
        // A result from before the save says nothing about what is stored now.
        self.probes.remove(&name);
        self.probe_tasks.remove(&name);
        self.follow(cx);
        if id.is_none() {
            self.navigate(Some(format!("server:mcp-server-{name}")), cx);
        } else if let Some(detail) = &mut self.detail {
            detail.saved();
        }
    }

    /// Ask the manager to connect once. It uses the stored secrets; only the name is sent.
    pub(super) fn probe(&mut self, name: String, cx: &mut Context<Self>) {
        self.probes.insert(name.clone(), Probe::Running);
        cx.notify();
        // Replacing the Task drops the old wait.
        self.probe_tasks.insert(
            name.clone(),
            cx.spawn(async move |this, cx| {
                let call = Box::pin(transport::unary_result::<ProbeReply>(
                    "mcpManager/probe",
                    json!({"name":name}),
                ));
                let deadline = cx.background_executor().timer(PROBE_DEADLINE);
                let probe = match select(call, deadline).await {
                    Either::Left((Ok(Some(reply)), _)) if reply.ok => Probe::Passed {
                        tools: reply.tool_names.len(),
                    },
                    Either::Left((Ok(reply), _)) => {
                        Probe::Failed(reply.unwrap_or_default().message)
                    }
                    Either::Left((Err(error), _)) => Probe::Failed(message(&error)),
                    Either::Right(_) => Probe::TimedOut,
                };
                let _ = this.update(cx, |this, cx| {
                    this.probe_tasks.remove(&name);
                    this.probes.insert(name, probe);
                    cx.notify();
                });
            }),
        );
    }

    /// Stop waiting for a test. The plugin process still ends it within its own limit.
    pub(super) fn stop_probe(&mut self, name: &str, cx: &mut Context<Self>) {
        if matches!(self.probes.get(name), Some(Probe::Running)) {
            self.probes.remove(name);
            self.probe_tasks.remove(name);
            cx.notify();
        }
    }

    /// Leaving a page gives up its test.
    pub(super) fn stop_running_probes(&mut self) {
        self.probes
            .retain(|_, probe| !matches!(probe, Probe::Running));
        self.probe_tasks.clear();
    }
}

/// English, Chinese, Japanese, Spanish, French, German, Russian, Portuguese.
const TEXTS: &[(&str, [&str; 8])] = &[
    (
        "stop",
        [
            "Stop",
            "停止",
            "停止",
            "Detener",
            "Arrêter",
            "Stoppen",
            "Остановить",
            "Parar",
        ],
    ),
    (
        "timedOut",
        [
            "Test failed: no answer in time",
            "测试失败：等待超时",
            "テストに失敗しました：時間内に応答がありません",
            "La prueba falló: no hubo respuesta a tiempo",
            "Échec du test : aucune réponse à temps",
            "Test fehlgeschlagen: keine Antwort in der Zeit",
            "Проверка не удалась: нет ответа вовремя",
            "Falha no teste: sem resposta a tempo",
        ],
    ),
];

pub(super) fn probe_text(language: &str, key: &str) -> &'static str {
    let column = ["en", "zh", "ja", "es", "fr", "de", "ru", "pt"]
        .iter()
        .position(|code| *code == language)
        .unwrap_or(0);
    TEXTS
        .iter()
        .find(|(name, _)| *name == key)
        .map_or("", |(_, texts)| texts[column])
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext};

    #[gpui::test]
    fn a_test_is_given_up_by_stop_and_by_leaving_the_page(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let controller = cx.new(|_| Controller::empty("en"));
            controller.update(cx, |c, cx| {
                c.select_page(Some("server:one"));
                c.probe("one".into(), cx);
                c.stop_probe("one", cx);
                assert!(!c.probes.contains_key("one") && !c.probe_tasks.contains_key("one"));

                c.probe("one".into(), cx);
                c.probes.insert("done".into(), Probe::Passed { tools: 2 });
                c.select_page(None);
                assert!(!c.probes.contains_key("one") && c.probe_tasks.is_empty());
                assert!(c.probes.contains_key("done"), "a finished result stays");
            });
        });
    }

    #[test]
    fn the_new_texts_are_there_in_every_language() {
        for language in ["en", "zh", "ja", "es", "fr", "de", "ru", "pt"] {
            assert!(!probe_text(language, "stop").is_empty());
            assert!(!probe_text(language, "timedOut").is_empty());
        }
    }
}
