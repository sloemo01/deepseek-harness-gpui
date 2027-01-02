//! The user's consent for each application, asked before the first snapshot,
//! launch or input reaches it.

use crate::grants::Foreground;
use crate::risky::Risk;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use dsh_core_tools::units::u022b::HarnessError;
use dsh_experimental_cua::units::u045b::{
    CuaAccessDecision, CuaApplicationGrant, CuaApplicationState, CuaPermissionStore,
};
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio;
use sha2::{Digest as _, Sha256};
use tokio::sync::broadcast;

const QUESTION: &str = "cua-app-access";
const SESSION: &str = "Allow for this session";
const DENY: &str = "Deny";
const ALWAYS: &str = "Always allow";
const NEVER: &str = "Always deny";

/// An application the helper resolved from a process, window, bundle ID or name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    pub name: String,
    pub bundle_id: Option<String>,
    pub path: Option<String>,
    pub pid: Option<i64>,
}

impl Application {
    /// Read the helper's answer to an `application` request.
    pub fn from_helper(answer: &Value) -> Self {
        let text = |key: &str| answer[key].as_str().map(str::to_owned);
        Self {
            name: text("name").unwrap_or_default(),
            bundle_id: text("bundleId"),
            path: text("path"),
            pid: answer["pid"].as_i64(),
        }
    }

    /// The identity consent is stored under: the bundle ID together with the
    /// location, so that a copy elsewhere is a different application.
    pub fn id(&self) -> String {
        let mut digest = Sha256::new();
        let process = if self.lasting() { None } else { self.pid };
        for part in [&self.bundle_id, &self.path, &process.map(|pid| pid.to_string())] {
            digest.update(part.as_deref().unwrap_or_default());
            digest.update([0]);
        }
        format!("{:x}", digest.finalize())
    }

    /// Whether a later launch can be recognized, which a saved grant needs.
    pub(crate) fn lasting(&self) -> bool {
        self.bundle_id.as_deref().is_some_and(|id| !id.trim().is_empty())
            && self.path.as_deref().is_some_and(|path| !path.trim().is_empty())
    }

    pub(crate) fn grant(&self) -> CuaApplicationGrant {
        CuaApplicationGrant {
            id: self.id(),
            name: self.name.clone(),
            executable_path: self.path.clone(),
        }
    }
}

/// Why a question went unanswered.
pub enum AskFailure {
    /// The user dismissed the question.
    Dismissed,
    /// Nobody can answer, such as in a delegated task.
    Unavailable(String),
    /// The tool call ended first, or the channel failed.
    Failed(HarnessError),
}

/// Host-owned, non-approval notice. Match the entire payload, not only its ID.
pub fn first_use_question() -> Value {
    json!({"questions":[{
        "id":"cua-first-use",
        "question":"New feature: computer use",
        "detail":concat!(
            "DeepSeek Harness can now operate desktop apps for you. ",
            "Computer use needs the Accessibility and Screen Recording permissions. ",
            "Open Plugin settings and grant them before you start. ",
            "You will be asked to approve any app before the agent accesses it, ",
            "actions run in the background whenever possible without taking over your mouse or keyboard unless you allow it, ",
            "and pressing Stop in the conversation stops all operations. ",
            "In Plugins → Computer use, you can turn this feature on or off and configure app permissions and preferences."
        ),
        "options":[{"label":"Got it"}]
    }]})
}

/// Saved grants, and decisions for each chat.
pub struct ApplicationAccess {
    store: CuaPermissionStore,
    /// One question at a time in each chat.
    asking: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    revoked: broadcast::Sender<String>,
    introduced: tokio::sync::watch::Sender<bool>,
}

impl ApplicationAccess {
    pub fn new(store: CuaPermissionStore) -> Self {
        Self {
            store, asking: Mutex::default(), revoked: broadcast::channel(16).0,
            introduced: tokio::sync::watch::channel(false).0,
        }
    }

    /// One acknowledgement wins across all live sessions. Dropping sibling
    /// requests cancels their UI, never their independent permission prompts.
    pub(crate) async fn first_use<F>(
        &self, ask: impl FnOnce(Value) -> F,
    ) -> Result<bool, HarnessError>
    where F: Future<Output = Result<bool, AskFailure>>,
    {
        let mut gate = self.introduced.subscribe();
        if *gate.borrow() { return Ok(false); }
        if !self.store.first_use_due() {
            self.introduced.send_replace(true);
            return Ok(false);
        }
        let question = first_use_question();
        let result = tokio::select! {
            biased;
            _ = gate.changed() => return Ok(false),
            result = async { ask(question).await } => result,
        };
        match result {
            Err(AskFailure::Failed(error)) => return Err(error),
            Ok(true) => (),
            _ => return Ok(false),
        }
        if self.introduced.send_replace(true) { return Ok(false); }
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            if store.dismiss_first_use().is_err() {
                dsh_prelude::tracing::warn!("Could not save computer-use introduction acknowledgement");
            }
        });
        Ok(true)
    }

    /// Return once `session` may use `application`, asking the user when there
    /// is no decision yet.
    ///
    /// # Errors
    /// The user refused, now or earlier, or could not be asked.
    pub async fn admit<F>(
        &self,
        session: &str,
        application: &Application,
        ask: impl FnOnce(Value) -> F,
    ) -> Result<(), HarnessError>
    where
        F: Future<Output = Result<Value, AskFailure>>,
    {
        self.admit_with_revocation(session, application, ask, || {}).await
    }

    /// The provider clears live handles at the same time that a remembered
    /// denial interrupts pending calls. A later retry cannot restore them.
    pub(crate) async fn admit_with_revocation<F>(
        &self,
        session: &str,
        application: &Application,
        ask: impl FnOnce(Value) -> F,
        invalidate: impl FnOnce(),
    ) -> Result<(), HarnessError>
    where
        F: Future<Output = Result<Value, AskFailure>>,
    {
        let id = application.id();
        if self.allowed(session, &id, application.lasting()) {
            return Ok(());
        }
        let turn = self.asking.lock().unwrap().entry(session.to_owned()).or_default().clone();
        let _turn = turn.lock().await;
        if self.allowed(session, &id, application.lasting()) {
            return Ok(());
        }
        let mut changes = self.revoked.subscribe();
        let (revoked, decision, _) = self.store.observe(&id, session);
        if decision.as_ref().is_some_and(|known| known.decision == CuaAccessDecision::Deny) {
            return Err(denied(application));
        }
        let savable = application.lasting() && self.store.persistent_available();
        let revoked_while_asking = async {
            while let Ok(removed) = changes.recv().await {
                if removed == id { break; }
            }
        };
        let response = tokio::select! {
            biased;
            () = revoked_while_asking => return Err(revoked_error(application)),
            response = ask(question(application, savable)) => response,
        };
        let answer = match response {
            Ok(answer) => chosen(&answer, QUESTION),
            Err(AskFailure::Dismissed) => None,
            Err(AskFailure::Unavailable(message)) => {
                return Err(HarnessError::harness(message, "APP_APPROVAL_UNAVAILABLE"));
            }
            Err(AskFailure::Failed(error)) => return Err(error),
        };
        if savable && answer.as_deref() == Some(NEVER) {
            // Stop other sessions even when the refusal could not be written.
            // The in-process store keeps the more restrictive state on failure.
            let saved = self.store.deny_always(application.grant());
            _ = self.revoked.send(id);
            invalidate();
            saved.map_err(stored)?;
            return Err(denied(application));
        }
        let always = savable && answer.as_deref() == Some(ALWAYS);
        if !always && answer.as_deref() != Some(SESSION) {
            // A one-time refusal, dismissal or malformed reply never persists.
            return Err(denied(application));
        }
        self.store.allow_if_current(
            session,
            application.grant(),
            always,
            Some((revoked, decision.map(|d| d.revision))),
        ).map_err(|error| match error.code {
            "APP_ACCESS_REVOKED" => revoked_error(application),
            "APP_ACCESS_DENIED" => denied(application),
            _ => stored(error),
        })?;
        Ok(())
    }

    /// Run `work` while `session` keeps its access to `application`: an
    /// approval of the application, or full control of the chat for an
    /// application the person has not denied.
    ///
    /// # Errors
    /// The user removed the access; `work` is dropped then.
    pub async fn during<T>(
        &self,
        session: &str,
        application: &Application,
        work: impl Future<Output = Result<T, HarnessError>>,
    ) -> Result<T, HarnessError> {
        let id = application.id();
        let covered = || {
            self.allowed(session, &id, application.lasting())
                || (crate::live::full_control(session) && !self.denied(session, application))
        };
        // Subscribed before the check, so that a later removal is always seen.
        let mut revoked = self.revoked.subscribe();
        if !covered() {
            return Err(revoked_error(application));
        }
        let removed = async {
            loop {
                match revoked.recv().await {
                    Ok(removed) if removed == id => return,
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) if covered() => {}
                    _ => return,
                }
            }
        };
        tokio::select! {
            biased;
            () = removed => Err(revoked_error(application)),
            result = work => if covered() { result } else { Err(revoked_error(application)) },
        }
    }

    /// Decisions for the permission page.
    pub fn status(&self) -> CuaApplicationState {
        self.store.status()
    }

    /// Forget saved and chat decisions, so that the next use asks again, and
    /// stop calls in progress.
    ///
    /// # Errors
    /// The decision could not be saved. Access has ended in this process.
    pub fn revoke(&self, id: &str) -> Result<(), HarnessError> {
        let saved = self.store.revoke(&id.to_owned());
        // Without a call in progress there is no receiver.
        _ = self.revoked.send(id.to_owned());
        saved.map_err(stored)
    }

    /// Let chats that were refused ask again, without granting access.
    ///
    /// # Errors
    /// The decision could not be saved.
    pub fn retry(&self, id: &str) -> Result<(), HarnessError> {
        self.store.retry_approval(&id.to_owned()).map_err(stored)
    }

    /// Pin a decision generation across prompts, discovery and helper queues.
    /// Even retrying an earlier refusal cannot revive an in-flight operation.
    pub(crate) fn generation(&self, session: &str, app: &Application) -> Result<u64, HarnessError> {
        let (generation, decision, _) = self.store.observe(&app.id(), session);
        if decision.is_some_and(|d| d.decision == CuaAccessDecision::Deny) {
            return Err(denied(app));
        }
        Ok(generation)
    }

    /// Whether the person denied this chat the application. Full control
    /// never covers that; revoking access ends full control instead.
    pub fn denied(&self, session: &str, application: &Application) -> bool {
        let (_, decision, _) = self.store.observe(&application.id(), session);
        decision.is_some_and(|known| known.decision == CuaAccessDecision::Deny)
    }

    /// Whether the person already allowed this chat the application.
    pub(crate) fn permitted(&self, session: &str, application: &Application) -> bool {
        self.allowed(session, &application.id(), application.lasting())
    }

    fn allowed(&self, session: &str, id: &str, stable: bool) -> bool {
        let (_, decision, always) = self.store.observe(id, session);
        match decision.map(|known| known.decision) {
            Some(CuaAccessDecision::Deny) => false,
            Some(CuaAccessDecision::Allow) => true,
            _ => stable && always,
        }
    }
}

/// Application access does not grant the right to interrupt the user's input.
/// This confirmation is deliberately not written to the permission store.
/// With `lasting`, the question also offers control of this application
/// process for [`crate::grants::LASTING_FOR`], and full control of the chat
/// ([`Foreground::Chat`]).
pub(crate) async fn confirm_foreground<F>(
    application: &Application,
    actions: &str,
    lasting: bool,
    ask: impl FnOnce(Value) -> F,
) -> Result<Foreground, HarnessError>
where
    F: Future<Output = Result<Value, AskFailure>>,
{
    const ID: &str = "cua-system-input";
    const ONCE: &str = "Allow once";
    const APPLICATION: &str = "Allow this app for 10 minutes";
    const CHAT: &str = "Allow full control for this chat";
    let subject = format!("{} · {actions}", application.name);
    let once = json!({
        "en": ONCE, "zh": "仅允许这一次", "ja": "今回のみ許可", "es": "Permitir una vez",
        "fr": "Autoriser une fois", "de": "Einmal erlauben", "ru": "Разрешить один раз", "pt": "Permitir uma vez",
    });
    let chat = json!({
        "en": CHAT, "zh": "允许本对话完全控制", "ja": "このチャットに完全な操作を許可",
        "es": "Permitir control total en este chat", "fr": "Autoriser le contrôle total pour ce chat",
        "de": "Volle Kontrolle für diesen Chat erlauben", "ru": "Разрешить полный контроль в этом чате",
        "pt": "Permitir controle total neste chat",
    });
    let application_grant = json!({
        "en": APPLICATION, "zh": "允许此应用 10 分钟", "ja": "このアプリを 10 分間許可",
        "es": "Permitir esta app 10 minutos", "fr": "Autoriser cette app 10 minutes",
        "de": "Diese App 10 Minuten erlauben", "ru": "Разрешить это приложение на 10 минут",
        "pt": "Permitir este app por 10 minutos",
    });
    // With lasting answers on, full control of the chat is the main answer,
    // so one approval covers the rest of the task.
    let (approve, approve_display) = if lasting {
        (CHAT, chat)
    } else {
        (ONCE, once.clone())
    };
    let asked = if lasting {
        json!({
            "en": "Bring this window forward and let the agent use your pointer and keyboard?",
            "zh": "将此窗口置于前台，并允许智能体使用你的鼠标和键盘吗？",
            "ja": "このウィンドウを前面に出し、エージェントにマウスとキーボードの使用を許可しますか？",
            "es": "¿Traer la ventana al frente y dejar que el agente use el puntero y el teclado?",
            "fr": "Mettre cette fenêtre au premier plan et laisser l’agent utiliser le pointeur et le clavier ?",
            "de": "Dieses Fenster in den Vordergrund holen und dem Agenten Maus und Tastatur überlassen?",
            "ru": "Вывести окно на передний план и разрешить агенту использовать мышь и клавиатуру?",
            "pt": "Trazer esta janela para a frente e deixar o agente usar o ponteiro e o teclado?",
        })
    } else {
        json!({
            "en": "Bring this window forward and allow this call to use your pointer and keyboard?",
            "zh": "将此窗口置于前台，并允许本次调用使用你的鼠标和键盘吗？",
            "ja": "このウィンドウを前面に出し、今回の操作でマウスとキーボードの使用を許可しますか？",
            "es": "¿Traer la ventana al frente y permitir usar el puntero y el teclado en esta llamada?",
            "fr": "Mettre cette fenêtre au premier plan et autoriser cet appel à utiliser le pointeur et le clavier ?",
            "de": "Dieses Fenster in den Vordergrund holen und Maus und Tastatur für diesen Aufruf freigeben?",
            "ru": "Вывести окно на передний план и разрешить этому вызову использовать мышь и клавиатуру?",
            "pt": "Trazer esta janela para a frente e permitir o uso do ponteiro e do teclado nesta chamada?",
        })
    };
    let display = json!({ "question": asked, "approve": approve_display });
    let mut question = json!({ "questions": [{
        "id": ID, "question": format!("{subject}: {}", display["question"]["en"].as_str().unwrap()),
        "detail": subject,
        "options": [{ "label": approve }, { "label": DENY }],
        "intent": { "kind": "approval", "approve": approve, "reject": DENY,
                    "subject": { "name": subject }, "display": display },
    }] });
    if lasting {
        let grants = json!([
            { "label": APPLICATION, "display": application_grant },
            { "label": ONCE, "display": once },
        ]);
        let item = &mut question["questions"][0];
        for grant in grants.as_array().unwrap() {
            item["options"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "label": grant["label"] }));
        }
        item["intent"]["grants"] = grants;
    }
    match ask(question).await {
        Ok(answer) => match chosen(&answer, ID).as_deref() {
            Some(ONCE) => Ok(Foreground::Once),
            Some(APPLICATION) if lasting => Ok(Foreground::Application),
            Some(CHAT) if lasting => Ok(Foreground::Chat),
            _ => Err(not_approved()),
        },
        Err(AskFailure::Failed(error)) => Err(error),
        Err(AskFailure::Unavailable(message)) => Err(HarnessError::harness(message, "APP_APPROVAL_UNAVAILABLE")),
        Err(_) => Err(not_approved()),
    }
}

/// Ask whether the agent may control the whole Mac for the rest of the chat,
/// for an action that reaches beyond one window: `reason` names it.
pub(crate) async fn confirm_full_control<F>(
    reason: &str,
    ask: impl FnOnce(Value) -> F,
) -> Result<(), HarnessError>
where
    F: Future<Output = Result<Value, AskFailure>>,
{
    const ID: &str = "cua-full-control";
    const CHAT: &str = "Allow full control for this chat";
    let display = json!({
        "question": {
            "en": "Let the agent control your whole Mac with your pointer and keyboard for the rest of this chat? Press Stop to end it.",
            "zh": "允许智能体在本对话剩余时间内用你的鼠标和键盘控制整台 Mac 吗？按“停止”即可结束。",
            "ja": "このチャットの残りの間、エージェントにマウスとキーボードで Mac 全体を操作させますか？停止を押すと終了します。",
            "es": "¿Dejar que el agente controle todo tu Mac con el puntero y el teclado durante el resto de este chat? Pulsa Detener para terminar.",
            "fr": "Laisser l’agent contrôler tout votre Mac avec le pointeur et le clavier pour le reste de ce chat ? Appuyez sur Arrêter pour y mettre fin.",
            "de": "Dem Agenten für den Rest dieses Chats erlauben, den ganzen Mac mit Maus und Tastatur zu steuern? Mit Stopp beenden.",
            "ru": "Разрешить агенту управлять всем Mac с помощью мыши и клавиатуры до конца этого чата? Нажмите «Стоп», чтобы завершить.",
            "pt": "Deixar o agente controlar todo o seu Mac com o ponteiro e o teclado pelo resto deste chat? Toque em Parar para encerrar.",
        },
        "approve": {
            "en": CHAT, "zh": "允许本对话完全控制", "ja": "このチャットに完全な操作を許可",
            "es": "Permitir control total en este chat", "fr": "Autoriser le contrôle total pour ce chat",
            "de": "Volle Kontrolle für diesen Chat erlauben", "ru": "Разрешить полный контроль в этом чате",
            "pt": "Permitir controle total neste chat",
        },
    });
    let question = json!({ "questions": [{
        "id": ID, "question": format!("{reason}: {}", display["question"]["en"].as_str().unwrap()),
        "options": [{ "label": CHAT }, { "label": DENY }],
        "intent": { "kind": "approval", "approve": CHAT, "reject": DENY,
                    "subject": { "name": reason }, "display": display },
    }] });
    match ask(question).await {
        Ok(answer) if chosen(&answer, ID).as_deref() == Some(CHAT) => Ok(()),
        Ok(_) => Err(not_approved()),
        Err(AskFailure::Failed(error)) => Err(error),
        Err(AskFailure::Unavailable(message)) => {
            Err(HarnessError::harness(message, "APP_APPROVAL_UNAVAILABLE"))
        }
        Err(_) => Err(not_approved()),
    }
}

/// Ask whether the agent may move one window onto a hidden display. Asked
/// every time; never kept as a grant.
pub(crate) async fn confirm_park<F>(
    application: &Application,
    ask: impl FnOnce(Value) -> F,
) -> Result<(), HarnessError>
where
    F: Future<Output = Result<Value, AskFailure>>,
{
    const ID: &str = "cua-park-window";
    const ALLOW: &str = "Allow";
    let subject = application.name.as_str();
    let display = json!({
        "question": {
            "en": "Move this window onto a hidden display so the agent can keep working in it? It comes back when the turn ends.",
            "zh": "将此窗口移到隐藏的显示器上，让智能体继续在其中操作吗？本轮结束时窗口会回到原处。",
            "ja": "このウィンドウを非表示のディスプレイに移動し、エージェントが作業を続けられるようにしますか？ターン終了時に元に戻ります。",
            "es": "¿Mover esta ventana a una pantalla oculta para que el agente siga trabajando en ella? Vuelve cuando termine el turno.",
            "fr": "Déplacer cette fenêtre sur un écran masqué pour que l'agent continue d'y travailler ? Elle revient à la fin du tour.",
            "de": "Dieses Fenster auf einen verborgenen Bildschirm verschieben, damit der Agent darin weiterarbeitet? Es kehrt am Ende der Runde zurück.",
            "ru": "Переместить это окно на скрытый дисплей, чтобы агент продолжал в нём работать? Оно вернётся в конце хода.",
            "pt": "Mover esta janela para uma tela oculta para o agente continuar trabalhando nela? Ela volta quando o turno terminar.",
        },
        "approve": {
            "en": ALLOW, "zh": "允许", "ja": "許可", "es": "Permitir",
            "fr": "Autoriser", "de": "Erlauben", "ru": "Разрешить", "pt": "Permitir",
        },
    });
    let question = json!({ "questions": [{
        "id": ID, "question": format!("{subject}: {}", display["question"]["en"].as_str().unwrap()),
        "options": [{ "label": ALLOW }, { "label": DENY }],
        "intent": { "kind": "approval", "approve": ALLOW, "reject": DENY,
                    "subject": { "name": subject }, "display": display },
    }] });
    let refused = || {
        HarnessError::harness(
            "Parking the window was not approved. Work in it where it is; do not retry this request.",
            "PARK_NOT_APPROVED",
        )
    };
    match ask(question).await {
        Ok(answer) if chosen(&answer, ID).as_deref() == Some(ALLOW) => Ok(()),
        Ok(_) => Err(refused()),
        Err(AskFailure::Failed(error)) => Err(error),
        Err(AskFailure::Unavailable(message)) => {
            Err(HarnessError::harness(message, "APP_APPROVAL_UNAVAILABLE"))
        }
        Err(_) => Err(refused()),
    }
}

/// Ask whether the agent may run Python in Blender for the rest of the chat.
/// Control of Blender's window does not say that: code also reaches files.
pub(crate) async fn confirm_code<F>(
    application: &Application,
    ask: impl FnOnce(Value) -> F,
) -> Result<(), HarnessError>
where
    F: Future<Output = Result<Value, AskFailure>>,
{
    const ID: &str = "cua-blender-code";
    const CHAT: &str = "Allow for this chat";
    let display = json!({
        "question": {
            "en": "Let the agent model in Blender with its own Python code for the rest of this chat? The code can also read and change your files.",
            "zh": "允许智能体在本对话剩余时间内用自己的 Python 代码在 Blender 中建模吗？代码也能读取和更改你的文件。",
            "ja": "このチャットの残りの間、エージェントが自分の Python コードで Blender のモデリングをすることを許可しますか？コードはファイルの読み取りと変更もできます。",
            "es": "¿Dejar que el agente modele en Blender con su propio código Python durante el resto de este chat? El código también puede leer y cambiar tus archivos.",
            "fr": "Laisser l’agent modéliser dans Blender avec son propre code Python pour le reste de ce chat ? Le code peut aussi lire et modifier vos fichiers.",
            "de": "Dem Agenten für den Rest dieses Chats erlauben, in Blender mit eigenem Python-Code zu modellieren? Der Code kann auch Ihre Dateien lesen und ändern.",
            "ru": "Разрешить агенту до конца этого чата моделировать в Blender с помощью своего кода на Python? Код также может читать и изменять ваши файлы.",
            "pt": "Deixar o agente modelar no Blender com o próprio código Python pelo resto deste chat? O código também pode ler e alterar seus arquivos.",
        },
        "approve": {
            "en": CHAT, "zh": "允许本对话", "ja": "このチャットで許可", "es": "Permitir en este chat",
            "fr": "Autoriser pour ce chat", "de": "Für diesen Chat erlauben", "ru": "Разрешить в этом чате",
            "pt": "Permitir neste chat",
        },
    });
    let question = json!({ "questions": [{
        "id": ID, "question": display["question"]["en"],
        "options": [{ "label": CHAT }, { "label": DENY }],
        "intent": { "kind": "approval", "approve": CHAT, "reject": DENY,
                    "subject": { "name": application.name }, "display": display },
    }] });
    let refused = || {
        HarnessError::harness(
            "Running code in Blender was not approved. Do not retry this request; work in Blender's window with the other tools, or ask the person how to go on.",
            "CODE_NOT_APPROVED",
        )
    };
    match ask(question).await {
        Ok(answer) if chosen(&answer, ID).as_deref() == Some(CHAT) => Ok(()),
        Ok(_) => Err(refused()),
        Err(AskFailure::Failed(error)) => Err(error),
        Err(AskFailure::Unavailable(message)) => {
            Err(HarnessError::harness(message, "APP_APPROVAL_UNAVAILABLE"))
        }
        Err(_) => Err(refused()),
    }
}

/// Ask once for each chat whether the agent may see the whole screen.
pub(crate) async fn confirm_screen<F>(ask: impl FnOnce(Value) -> F) -> Result<(), HarnessError>
where
    F: Future<Output = Result<Value, AskFailure>>,
{
    const CHAT: &str = "Allow for this chat";
    let display = json!({
        "question": {
            "en": "Let the agent take pictures of your whole screen, with the windows of every app on it, for the rest of this chat? Apps set to Always deny stay out.",
            "zh": "允许智能体在本对话剩余时间内截取你的整个屏幕，包括屏幕上所有应用的窗口吗？设为“始终拒绝”的应用不会出现。",
            "ja": "このチャットの残りの間、エージェントが画面全体を、表示中のすべてのアプリのウィンドウごと撮影することを許可しますか？「常に拒否」にしたアプリは写りません。",
            "es": "¿Dejar que el agente capture toda tu pantalla, con las ventanas de todas las apps, durante el resto de este chat? Las apps en «Denegar siempre» no aparecen.",
            "fr": "Laisser l’agent capturer tout votre écran, avec les fenêtres de toutes les apps, pour le reste de ce chat ? Les apps réglées sur « Toujours refuser » n’y figurent pas.",
            "de": "Dem Agenten für den Rest dieses Chats erlauben, Bilder Ihres ganzen Bildschirms mit den Fenstern aller Apps aufzunehmen? Apps mit „Immer ablehnen“ bleiben außen vor.",
            "ru": "Разрешить агенту до конца этого чата делать снимки всего экрана с окнами всех приложений? Приложения со значением «Всегда отклонять» на снимок не попадут.",
            "pt": "Deixar o agente capturar toda a sua tela, com as janelas de todos os apps, pelo resto deste chat? Os apps em “Sempre negar” ficam de fora.",
        },
        "approve": {
            "en": CHAT, "zh": "允许本对话", "ja": "このチャットで許可", "es": "Permitir en este chat",
            "fr": "Autoriser pour ce chat", "de": "Für diesen Chat erlauben", "ru": "Разрешить в этом чате",
            "pt": "Permitir neste chat",
        },
    });
    approval("cua-screen", "Screen", CHAT, display, ask, || {
        HarnessError::harness(
            "A picture of the whole screen was not approved. Do not retry this request; read the window of one application instead.",
            "SCREEN_NOT_APPROVED",
        )
    }).await
}

/// Ask before one action that loses files, ends the session or runs a command
/// that can. Asked every time; never kept as a grant.
pub(crate) async fn confirm_risk<F>(
    risk: &Risk,
    application: Option<&Application>,
    ask: impl FnOnce(Value) -> F,
) -> Result<(), HarnessError>
where
    F: Future<Output = Result<Value, AskFailure>>,
{
    const ONCE: &str = "Allow once";
    const LANGUAGES: [&str; 8] = ["en", "zh", "ja", "es", "fr", "de", "ru", "pt"];
    let questions = match risk {
        Risk::EmptyTrash => [
            "Let the agent empty the Trash? This can't be undone.", "允许智能体清空废纸篓吗？此操作无法撤销。",
            "エージェントがゴミ箱を空にすることを許可しますか？取り消せません。", "¿Dejar que el agente vacíe la Papelera? No se puede deshacer.",
            "Laisser l’agent vider la corbeille ? Cette action est irréversible.", "Dem Agenten erlauben, den Papierkorb zu leeren? Das lässt sich nicht rückgängig machen.",
            "Разрешить агенту очистить Корзину? Отменить это нельзя.", "Deixar o agente esvaziar o Lixo? Isso não pode ser desfeito.",
        ],
        Risk::DeleteNow => [
            "Let the agent delete the selected files at once, without the Trash? This can't be undone.", "允许智能体不经废纸篓直接删除所选文件吗？此操作无法撤销。",
            "エージェントが選択中のファイルをゴミ箱に入れずすぐに削除することを許可しますか？取り消せません。", "¿Dejar que el agente elimine ya los archivos seleccionados, sin pasar por la Papelera? No se puede deshacer.",
            "Laisser l’agent supprimer tout de suite les fichiers sélectionnés, sans passer par la corbeille ? Cette action est irréversible.", "Dem Agenten erlauben, die ausgewählten Dateien sofort und ohne Papierkorb zu löschen? Das lässt sich nicht rückgängig machen.",
            "Разрешить агенту сразу удалить выбранные файлы, минуя Корзину? Отменить это нельзя.", "Deixar o agente apagar já os arquivos selecionados, sem passar pelo Lixo? Isso não pode ser desfeito.",
        ],
        Risk::LockScreen => [
            "Let the agent lock the screen? You need your password to go on.", "允许智能体锁定屏幕吗？继续使用需要输入密码。",
            "エージェントが画面をロックすることを許可しますか？続けるにはパスワードが必要です。", "¿Dejar que el agente bloquee la pantalla? Necesitarás tu contraseña para seguir.",
            "Laisser l’agent verrouiller l’écran ? Votre mot de passe sera nécessaire pour continuer.", "Dem Agenten erlauben, den Bildschirm zu sperren? Danach brauchen Sie Ihr Passwort.",
            "Разрешить агенту заблокировать экран? Чтобы продолжить, понадобится пароль.", "Deixar o agente bloquear a tela? Você vai precisar da sua senha para continuar.",
        ],
        Risk::LogOut => [
            "Let the agent log you out of this Mac? Open apps will quit.", "允许智能体让你退出登录这台 Mac 吗？打开的应用会退出。",
            "エージェントがこの Mac からログアウトすることを許可しますか？開いているアプリは終了します。", "¿Dejar que el agente cierre tu sesión en este Mac? Se cerrarán las apps abiertas.",
            "Laisser l’agent fermer votre session sur ce Mac ? Les apps ouvertes seront quittées.", "Dem Agenten erlauben, Sie von diesem Mac abzumelden? Offene Apps werden beendet.",
            "Разрешить агенту завершить ваш сеанс на этом Mac? Открытые приложения закроются.", "Deixar o agente encerrar sua sessão neste Mac? Os apps abertos serão fechados.",
        ],
        Risk::TurnOff => [
            "Let the agent restart or shut down this Mac? Open apps will quit.", "允许智能体重新启动或关闭这台 Mac 吗？打开的应用会退出。",
            "エージェントがこの Mac を再起動またはシステム終了することを許可しますか？開いているアプリは終了します。", "¿Dejar que el agente reinicie o apague este Mac? Se cerrarán las apps abiertas.",
            "Laisser l’agent redémarrer ou éteindre ce Mac ? Les apps ouvertes seront quittées.", "Dem Agenten erlauben, diesen Mac neu zu starten oder auszuschalten? Offene Apps werden beendet.",
            "Разрешить агенту перезагрузить или выключить этот Mac? Открытые приложения закроются.", "Deixar o agente reiniciar ou desligar este Mac? Os apps abertos serão fechados.",
        ],
        Risk::Command(_) => [
            "Let the agent type this command? It runs what it downloads, or deletes or overwrites a lot.", "允许智能体输入这条命令吗？它会运行下载的内容，或删除、覆盖大量数据。",
            "エージェントがこのコマンドを入力することを許可しますか？ダウンロードしたものを実行するか、大量のデータを削除または上書きします。", "¿Dejar que el agente escriba este comando? Ejecuta lo que descarga, o borra o sobrescribe muchos datos.",
            "Laisser l’agent saisir cette commande ? Elle exécute ce qu’elle télécharge, ou supprime ou écrase beaucoup de données.", "Dem Agenten erlauben, diesen Befehl einzugeben? Er führt aus, was er herunterlädt, oder löscht oder überschreibt viel.",
            "Разрешить агенту ввести эту команду? Она запускает скачанное либо удаляет или перезаписывает много данных.", "Deixar o agente digitar este comando? Ele executa o que baixa, ou apaga ou sobrescreve muitos dados.",
        ],
    };
    // The command itself stands below the question, the same in every language.
    let shown = match risk {
        Risk::Command(line) if line.chars().count() > LONGEST_COMMAND => {
            format!("\n{}…", line.chars().take(LONGEST_COMMAND).collect::<String>())
        }
        Risk::Command(line) => format!("\n{line}"),
        _ => String::new(),
    };
    let question: serde_json::Map<String, Value> = LANGUAGES
        .iter()
        .zip(questions)
        .map(|(language, question)| ((*language).to_owned(), json!(format!("{question}{shown}"))))
        .collect();
    let display = json!({
        "question": question,
        "approve": {
            "en": ONCE, "zh": "允许一次", "ja": "今回だけ許可", "es": "Permitir una vez", "fr": "Autoriser une fois",
            "de": "Einmal erlauben", "ru": "Разрешить один раз", "pt": "Permitir uma vez",
        },
    });
    let subject = application.map_or("Mac", |application| application.name.as_str());
    approval("cua-risk", subject, ONCE, display, ask, || {
        HarnessError::harness(
            "The person did not allow this action, and nothing of this call was done. Do not retry it or do the same another way; go on without it or ask them.",
            "RISK_NOT_APPROVED",
        )
    }).await
}

/// How much of a command the question shows.
const LONGEST_COMMAND: usize = 300;

/// One question with the answers `allow` and Deny.
async fn approval<F>(
    id: &str,
    subject: &str,
    allow: &str,
    display: Value,
    ask: impl FnOnce(Value) -> F,
    refused: impl Fn() -> HarnessError,
) -> Result<(), HarnessError>
where
    F: Future<Output = Result<Value, AskFailure>>,
{
    let question = json!({ "questions": [{
        "id": id, "question": display["question"]["en"],
        "options": [{ "label": allow }, { "label": DENY }],
        "intent": { "kind": "approval", "approve": allow, "reject": DENY,
                    "subject": { "name": subject }, "display": display },
    }] });
    match ask(question).await {
        Ok(answer) if chosen(&answer, id).as_deref() == Some(allow) => Ok(()),
        Err(AskFailure::Failed(error)) => Err(error),
        Err(AskFailure::Unavailable(message)) => Err(HarnessError::harness(message, "APP_APPROVAL_UNAVAILABLE")),
        _ => Err(refused()),
    }
}

fn not_approved() -> HarnessError {
    HarnessError::harness(
        "Foreground control was not approved. Stay in the background; do not retry this request.",
        "FOREGROUND_NOT_APPROVED",
    )
}

/// The one label the user selected. Free text never grants access.
fn chosen(answer: &Value, id: &str) -> Option<String> {
    let [answer] = answer["answers"].as_array()?.as_slice() else { return None };
    if answer["id"] != id || answer.get("custom").is_some_and(|text| {
        !text.as_str().is_some_and(|text| text.trim().is_empty())
    }) {
        return None;
    }
    match answer["selected"].as_array()?.as_slice() {
        [label] => label.as_str().map(str::to_owned),
        _ => None,
    }
}

fn stored(error: impl std::fmt::Display) -> HarnessError {
    HarnessError::harness(error.to_string(), "PERMISSION_STORE_IO")
}

fn denied(application: &Application) -> HarnessError {
    HarnessError::harness(
        format!(
            "The user denied access to {}. Do not retry or use another tool to bypass this decision.",
            application.name
        ),
        "APP_ACCESS_DENIED",
    )
}

fn revoked_error(application: &Application) -> HarnessError {
    HarnessError::harness(
        format!("Access to {} was removed. Stop using this application.", application.name),
        "APP_ACCESS_REVOKED",
    )
}

/// The request the approval card draws. The wire labels stay English; the
/// client shows `display` in its own language.
fn question(application: &Application, savable: bool) -> Value {
    let mut options = vec![json!({ "label": SESSION }), json!({ "label": DENY })];
    let display = display(savable);
    let mut intent = json!({
        "kind": "approval", "approve": SESSION, "reject": DENY,
        "subject": { "name": application.name }, "display": display,
    });
    if savable {
        intent["remember"] = json!({"approve": ALWAYS, "reject": NEVER});
        options.extend([json!({ "label": ALWAYS }), json!({ "label": NEVER })]);
    }
    json!({ "questions": [{
        "id": QUESTION,
        "question": format!(
            "Allow computer use to launch if needed, read, capture, and control {}?",
            application.name
        ),
        "detail": display["detail"]["en"],
        "options": options,
        "intent": intent,
    }] })
}

/// The persistent card uses the shared Allow label. The limited card names
/// its session scope both on the button and in the description.
fn display(savable: bool) -> Value {
    let question = json!({
        "en": "Allow agent to control this application via computer use?",
        "zh": "允许智能体自动操作此应用吗？",
        "ja": "エージェントが Computer Use でこのアプリを操作することを許可しますか？",
        "es": "¿Permitir que el agente controle esta aplicación mediante Computer Use?",
        "fr": "Autoriser l’agent à contrôler cette application via Computer Use ?",
        "de": "Darf der Agent diese Anwendung über Computer Use steuern?",
        "ru": "Разрешить агенту управлять этим приложением через Computer Use?",
        "pt": "Permitir que o agente controle este aplicativo via Computer Use?",
    });
    if savable {
        let detail = json!({
            "en": "Once allowed, the agent can view and operate this app. You can manage app permissions anytime in plugin settings.",
            "zh": "允许后，智能体将能够查看并操作此应用。你可随时在插件设置中管理应用权限。",
            "ja": "許可すると、エージェントはこのアプリの内容を確認して操作できます。アプリの権限はプラグイン設定からいつでも管理できます。",
            "es": "Si lo permites, el agente podrá ver y controlar esta aplicación. Puedes gestionar los permisos de las aplicaciones en cualquier momento en la configuración del complemento.",
            "fr": "Une fois autorisé, l’agent peut consulter et utiliser cette application. Vous pouvez gérer les autorisations des applications à tout moment dans les paramètres du plugin.",
            "de": "Nach der Freigabe kann der Agent diese App einsehen und bedienen. Sie können App-Berechtigungen jederzeit in den Plugin-Einstellungen verwalten.",
            "ru": "После разрешения агент сможет просматривать это приложение и управлять им. Управлять разрешениями приложений можно в любое время в настройках плагина.",
            "pt": "Depois de permitido, o agente poderá visualizar e operar este aplicativo. Você pode gerenciar as permissões de aplicativos a qualquer momento nas configurações do plugin.",
        });
        return json!({ "question": question, "detail": detail });
    }
    let detail = json!({
        "en": "Once allowed, the agent can view and operate this app for this session.",
        "zh": "允许后，智能体将能在本会话内查看并操作此应用。",
        "ja": "許可すると、エージェントはこのセッション中にこのアプリの内容を確認して操作できます。",
        "es": "Si lo permites, el agente podrá ver y controlar esta aplicación durante esta sesión.",
        "fr": "Une fois autorisé, l’agent peut consulter et utiliser cette application pendant cette session.",
        "de": "Nach der Freigabe kann der Agent diese App für diese Sitzung einsehen und bedienen.",
        "ru": "После разрешения агент сможет просматривать это приложение и управлять им в этом сеансе.",
        "pt": "Depois de permitido, o agente poderá visualizar e operar este aplicativo nesta sessão.",
    });
    let approve = json!({
        "en": "Allow for this session",
        "zh": "本会话允许",
        "ja": "このセッションで許可",
        "es": "Permitir durante esta sesión",
        "fr": "Autoriser pour cette session",
        "de": "Für diese Sitzung zulassen",
        "ru": "Разрешить для этого сеанса",
        "pt": "Permitir nesta sessão",
    });
    json!({ "question": question, "detail": detail, "approve": approve })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn notes() -> Application {
        Application {
            name: "Notes".into(),
            bundle_id: Some("com.apple.Notes".into()),
            path: Some("/System/Applications/Notes.app".into()),
            pid: Some(7),
        }
    }

    pub(crate) struct Fixture(std::path::PathBuf);

    impl AsRef<std::path::Path> for Fixture {
        fn as_ref(&self) -> &std::path::Path { &self.0 }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // Only unlink the two known synthetic files under the exact private
            // directory we created. Never recurse or follow a substituted path.
            let Some(dir) = self.0.parent() else { return };
            if !dir.is_absolute() || dir.canonicalize().ok().as_deref() != Some(dir)
                || self.0 != dir.join("mock.json")
                || !dir.file_name().unwrap_or_default().to_string_lossy()
                    .starts_with(&format!("dsh-access-{}-", std::process::id()))
            { return; }
            for name in ["mock.json", "mock.tmp"] {
                let file = dir.join(name);
                if file.canonicalize().ok().as_ref() == Some(&file) {
                    let _ = std::fs::remove_file(file);
                }
            }
            let _ = std::fs::remove_dir(dir);
        }
    }

    /// Access whose lasting answers can be saved, in a directory of its own.
    pub(crate) fn access(name: &str) -> (ApplicationAccess, Fixture) {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().canonicalize().unwrap()
            .join(format!("dsh-access-{}-{nonce}-{name}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&dir).unwrap();
        let path = Fixture(dir.join("mock.json"));
        (ApplicationAccess::new(CuaPermissionStore::persistent(&path, &[]).unwrap()), path)
    }

    async fn answer(access: &ApplicationAccess, session: &str, label: &str) -> Result<(), HarnessError> {
        let answer = json!({"answers": [{"id": QUESTION, "selected": [label]}]});
        access.admit(session, &notes(), |_| async { Ok(answer) }).await
    }

    async fn unasked(access: &ApplicationAccess, session: &str) -> Result<(), HarnessError> {
        access.admit(session, &notes(), |_| async { panic!("the user was asked") }).await
    }

    fn code(result: Result<(), HarnessError>) -> String {
        result.unwrap_err().code.unwrap()
    }

    #[tokio::test]
    async fn notice_skip_is_retryable_and_only_one_session_is_attended() {
        let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
        assert!(!access.first_use(|question| async move {
            assert_eq!(question["questions"][0]["options"], json!([{"label":"Got it"}]));
            assert!(question["questions"][0].get("intent").is_none());
            assert!(question.get("callId").is_none());
            Ok(false)
        }).await.unwrap());
        let waiting = access.first_use(|_| std::future::pending());
        let winner = access.first_use(|_| async { Ok(true) });
        let (other, attended) = tokio::join!(biased; waiting, winner);
        assert!(!other.unwrap());
        assert!(attended.unwrap());
        assert!(!access.first_use(|_| async { panic!("notice appeared twice") }).await.unwrap());
        assert!(access.store.state().applications.is_empty());
        assert_eq!(code(answer(&access, "a", DENY).await), "APP_ACCESS_DENIED");
    }

    #[tokio::test]
    async fn stored_refusal_skips_notice_and_ack_survives_reopen() {
        let (used, _fixture) = access("first-denied");
        assert_eq!(code(answer(&used, "a", NEVER).await), "APP_ACCESS_DENIED");
        assert!(!used.first_use(|_| async { panic!("not a fresh profile") }).await.unwrap());
        let (fresh, path) = access("first-reopen");
        fresh.store.dismiss_first_use().unwrap();
        let reopened = CuaPermissionStore::persistent(&path, &[]).unwrap();
        assert!(!reopened.first_use_due());
        assert!(reopened.state().applications.is_empty());
    }

    #[tokio::test]
    async fn foreground_needs_a_distinct_affirmative_selection_each_time() {
        let app = notes();
        let ok = json!({"answers": [{"id": "cua-system-input", "selected": ["Allow once"]}]});
        let answer = confirm_foreground(&app, "drag", false, |prompt| async move {
            let question = &prompt["questions"][0];
            assert!(question["intent"]["always"].is_null());
            assert!(question["intent"]["grants"].is_null());
            assert_eq!(question["options"].as_array().unwrap().len(), 2);
            assert!(question["question"].as_str().unwrap().contains("Notes · drag"));
            Ok(ok)
        }).await.unwrap();
        assert_eq!(answer, Foreground::Once);
        for refusal in [
            Err(AskFailure::Dismissed),
            Ok(json!({"answers": [{"id": QUESTION, "selected": [SESSION]}]})),
            Ok(json!({"answers": [{"id": "cua-system-input", "selected": []}]})),
            Ok(json!({"answers": [{"id": "cua-system-input", "selected": ["Allow once"], "custom": "yes"}]})),
        ] {
            let result = confirm_foreground(&app, "drag", false, |_| async { refusal }).await;
            assert_eq!(code(result.map(drop)), "FOREGROUND_NOT_APPROVED");
        }
        // A lasting choice is refused when it was not offered.
        let lasting = json!({"answers": [{"id": "cua-system-input", "selected": ["Allow this window for 10 minutes"]}]});
        let result = confirm_foreground(&app, "drag", false, |_| async { Ok(lasting) }).await;
        assert_eq!(code(result.map(drop)), "FOREGROUND_NOT_APPROVED");
    }

    #[tokio::test]
    async fn timed_grants_are_offered_only_when_turned_on() {
        let app = notes();
        for (label, expected) in [
            ("Allow once", Foreground::Once),
            ("Allow this app for 10 minutes", Foreground::Application),
            ("Allow full control for this chat", Foreground::Chat),
        ] {
            let answer = json!({"answers": [{"id": "cua-system-input", "selected": [label]}]});
            let chosen = confirm_foreground(&app, "drag", true, |prompt| async move {
                let question = &prompt["questions"][0];
                assert_eq!(question["options"].as_array().unwrap().len(), 4);
                assert!(question["intent"]["always"].is_null());
                assert_eq!(
                    question["intent"]["grants"][0]["display"]["en"],
                    "Allow this app for 10 minutes"
                );
                assert_eq!(
                    question["intent"]["grants"][1]["display"]["en"],
                    "Allow once"
                );
                assert_eq!(
                    question["intent"]["approve"],
                    "Allow full control for this chat"
                );
                Ok(answer)
            }).await.unwrap();
            assert_eq!(chosen, expected);
        }
    }

    #[tokio::test]
    async fn remembered_refusal_invalidates_grants_and_retry_asks_again() {
        let (access, path) = access("remember-deny");
        answer(&access, "first", SESSION).await.unwrap();
        let mut invalidated = false;
        let result = access.admit_with_revocation("second", &notes(), |request| async move {
            let item = &request["questions"][0];
            assert_eq!(item["intent"]["remember"], json!({"approve":ALWAYS, "reject":NEVER}));
            assert_eq!(item["options"].as_array().unwrap().len(), 4);
            assert!(item["intent"]["display"].get("approve").is_none());
            assert_eq!(item["intent"]["display"]["detail"].as_object().unwrap().len(), 8);
            Ok(json!({"answers":[{"id":QUESTION, "selected":[NEVER]}]}))
        }, || invalidated = true).await;
        assert!(invalidated);
        assert_eq!(code(result), "APP_ACCESS_DENIED");
        assert_eq!(code(unasked(&access, "first").await), "APP_ACCESS_DENIED");
        assert_eq!(access.status().blocked_apps.len(), 1);
        let reopened = ApplicationAccess::new(CuaPermissionStore::persistent(&path, &[]).unwrap());
        assert_eq!(code(unasked(&reopened, "third").await), "APP_ACCESS_DENIED");
        reopened.retry(&notes().id()).unwrap();
        assert!(reopened.status().blocked_apps.is_empty());
        assert_eq!(code(answer(&reopened, "first", DENY).await), "APP_ACCESS_DENIED");
        answer(&reopened, "first", SESSION).await.unwrap();
    }

    #[tokio::test]
    async fn stale_approval_cannot_undo_a_concurrent_refusal() {
        let (access, _fixture) = access("race");
        let result = access.admit("a", &notes(), |_| async {
            assert_eq!(code(answer(&access, "b", NEVER).await), "APP_ACCESS_DENIED");
            Ok(json!({"answers":[{"id":QUESTION,"selected":[ALWAYS]}]}))
        }).await;
        assert_eq!(code(result), "APP_ACCESS_REVOKED");
        assert!(access.status().allowed_apps.is_empty());
        assert!(access.denied("a", &notes()));
    }

    #[tokio::test]
    async fn unoffered_and_ambiguous_responses_cannot_persist_or_authorize() {
        let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
        for label in [NEVER, ALWAYS] {
            assert_eq!(code(answer(&access, "a", label).await), "APP_ACCESS_DENIED");
        }
        let duplicate = json!({"answers":[{"id":QUESTION,"selected":[SESSION]},
                                         {"id":QUESTION,"selected":[DENY]}]});
        let result = access.admit("a", &notes(), |request| async move {
            let item = &request["questions"][0];
            assert!(item["intent"].get("remember").is_none());
            assert_eq!(item["intent"]["display"]["approve"]["en"], SESSION);
            assert_eq!(item["options"].as_array().unwrap().len(), 2);
            Ok(duplicate)
        }).await;
        assert_eq!(code(result), "APP_ACCESS_DENIED");
        assert!(access.store.state().applications.is_empty());
    }

    #[tokio::test]
    async fn timeout_is_never_a_grant_or_an_ordinary_foreground_refusal() {
        let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
        let result = access.admit("a", &notes(), |_| async {
            Err(AskFailure::Failed(HarnessError::harness("timeout", "APP_ACCESS_TIMED_OUT")))
        }).await;
        assert_eq!(code(result), "APP_ACCESS_TIMED_OUT");
        assert!(access.store.state().applications.is_empty());
        let result = confirm_foreground(&notes(), "test", false, |prompt| async move {
            assert!(!prompt["questions"][0]["detail"].as_str().unwrap().is_empty());
            Err(AskFailure::Failed(HarnessError::harness("timeout", "SYSTEM_INPUT_APPROVAL_TIMED_OUT")))
        }).await;
        assert_eq!(code(result.map(drop)), "SYSTEM_INPUT_APPROVAL_TIMED_OUT");
        let unoffered = confirm_foreground(&notes(), "test", true, |_| async {
            Ok(json!({"answers":[{"id":"cua-system-input","selected":["Allow this window for 10 minutes"]}]}))
        }).await;
        assert_eq!(code(unoffered.map(drop)), "FOREGROUND_NOT_APPROVED");
    }

    #[tokio::test]
    async fn a_session_grant_covers_one_chat() {
        let (access, _fixture) = access("session");
        answer(&access, "a", SESSION).await.unwrap();
        unasked(&access, "a").await.unwrap();
        assert_eq!(code(answer(&access, "b", DENY).await), "APP_ACCESS_DENIED");
        // A refusal is not saved: the next call in that chat asks again.
        assert!(access.status().allowed_apps.is_empty());
        assert!(access.status().blocked_apps.is_empty());
        answer(&access, "b", SESSION).await.unwrap();
    }

    #[tokio::test]
    async fn a_saved_grant_covers_every_chat_after_a_restart_until_revoked() {
        let (access, path) = access("always");
        answer(&access, "a", ALWAYS).await.unwrap();
        let restarted = ApplicationAccess::new(CuaPermissionStore::persistent(&path, &[]).unwrap());
        unasked(&restarted, "b").await.unwrap();
        restarted.revoke(&notes().id()).unwrap();
        assert!(restarted.status().allowed_apps.is_empty());
        assert!(restarted.status().blocked_apps.is_empty());
        for chat in ["a", "b"] {
            assert_eq!(code(answer(&restarted, chat, DENY).await), "APP_ACCESS_DENIED");
            answer(&restarted, chat, SESSION).await.unwrap();
        }
    }

    #[tokio::test]
    async fn revoking_a_remembered_refusal_asks_again() {
        let (access, _fixture) = access("revoke-never");
        assert_eq!(code(answer(&access, "a", NEVER).await), "APP_ACCESS_DENIED");
        assert_eq!(code(unasked(&access, "a").await), "APP_ACCESS_DENIED");
        access.revoke(&notes().id()).unwrap();
        assert!(access.status().blocked_apps.is_empty());
        answer(&access, "a", SESSION).await.unwrap();
    }

    #[tokio::test]
    async fn free_text_several_choices_and_dismissal_refuse() {
        let refusals = [
            Ok(json!({"answers": [{"id": QUESTION, "selected": [SESSION], "custom": "yes"}]})),
            Ok(json!({"answers": [{"id": QUESTION, "selected": [SESSION, ALWAYS]}]})),
            Ok(json!({"answers": [{"id": "other", "selected": [SESSION]}]})),
            Err(AskFailure::Dismissed),
        ];
        for (index, refusal) in refusals.into_iter().enumerate() {
            let (access, _fixture) = access(&format!("refusal-{index}"));
            let result = access.admit("a", &notes(), |_| async { refusal }).await;
            assert_eq!(code(result), "APP_ACCESS_DENIED");
            assert!(access.status().blocked_apps.is_empty());
            answer(&access, "a", SESSION).await.unwrap();
        }
    }

    #[tokio::test]
    async fn an_unanswerable_question_leaves_no_decision() {
        let (access, _fixture) = access("unavailable");
        let result = access
            .admit("a", &notes(), |_| async { Err(AskFailure::Unavailable("delegated".into())) })
            .await;
        assert_eq!(code(result), "APP_APPROVAL_UNAVAILABLE");
        answer(&access, "a", SESSION).await.unwrap();
    }

    #[tokio::test]
    async fn removing_access_stops_a_call_in_progress() {
        let (access, _fixture) = access("during");
        answer(&access, "a", SESSION).await.unwrap();
        let notes = notes();
        let work = access.during("a", &notes, std::future::pending::<Result<(), _>>());
        let revoke = async {
            tokio::task::yield_now().await;
            access.revoke(&"0".repeat(64)).unwrap();
            tokio::task::yield_now().await;
            access.revoke(&notes.id()).unwrap();
        };
        let (result, ()) = tokio::join!(work, revoke);
        assert_eq!(code(result), "APP_ACCESS_REVOKED");
        let result = access.during("a", &notes, async { Ok(()) }).await;
        assert_eq!(code(result), "APP_ACCESS_REVOKED");
    }

    #[test]
    fn a_process_without_a_bundle_is_known_only_by_its_process() {
        let tool = |pid| Application { name: "tool".into(), bundle_id: None, path: None, pid: Some(pid) };
        assert_ne!(tool(1).id(), tool(2).id());
        let mut moved = notes();
        moved.pid = None;
        assert_eq!(moved.id(), notes().id());
        moved.path = Some("/tmp/Notes.app".into());
        assert_ne!(moved.id(), notes().id());
        assert!(question(&tool(1), false)["questions"][0]["intent"].get("always").is_none());
    }
}
