//! Settings > Claude Agent: signing in to the person's own Claude Code and out
//! of it, how much of its plan is used, and the switch that lets it use
//! subagents in DSH. The Host's side is `webhost/claude_code.rs`, which answers
//! the app's window alone.
pub(super) mod usage;

use std::{rc::Rc, time::Duration};

use dsh_client_ui_primitives::units::{
    u129a::{ButtonKind, ButtonSize, button},
    u131a::render::{ModalProps, modal},
    u131b::controls::{StateDotAppearance, StateDotState, state_dot, switch_control},
};
use dsh_ui_prelude::{ActiveTheme, Locale, metrics::radius};
use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, Div, FontWeight, IntoElement,
    ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use serde_json::{Value, json};

use super::{
    Hero,
    codex::{frame, plain_button},
    session_menu::local_copy,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::transport;

#[cfg(not(target_arch = "wasm32"))]
const API: &str = "/api/claude-code";

type Copy = &'static [(Locale, &'static str)];

/// DSH's name for its part that runs Claude Code. Anthropic's branding rules
/// allow this one and not "Claude Code", which stays the name of the program.
const NAME: &str = "Claude Agent";
const TITLE: Copy = &[
    (Locale::En, "Let Claude Code use subagents in DSH"),
    (Locale::Zh, "让 Claude Code 使用 DSH 中的子智能体"),
    (
        Locale::Ja,
        "Claude Code に DSH のサブエージェントを使わせる",
    ),
    (Locale::Es, "Permitir que Claude Code use subagentes en DSH"),
    (
        Locale::Fr,
        "Laisser Claude Code utiliser des sous-agents dans DSH",
    ),
    (Locale::De, "Claude Code Subagenten in DSH verwenden lassen"),
    (
        Locale::Ru,
        "Разрешить Claude Code использовать субагентов в DSH",
    ),
    (
        Locale::Pt,
        "Permitir que o Claude Code use subagentes no DSH",
    ),
];
const ABOUT: Copy = &[
    (
        Locale::En,
        "Claude can start subagents with any model set up in DSH, message them and stop them. They stay together in one chat and never have more permissions than it does.",
    ),
    (
        Locale::Zh,
        "Claude 可以用 DSH 中设置的任意模型启动子智能体，向它们发送消息，也可以停止它们。它们都在同一个对话中，权限不会超过该对话",
    ),
    (
        Locale::Ja,
        "Claude は、DSH に設定した任意のモデルでサブエージェントを開始し、メッセージを送り、停止できます。サブエージェントは 1 つのチャットにまとまり、そのチャットの権限を超えることはありません。",
    ),
    (
        Locale::Es,
        "Claude puede iniciar subagentes con cualquier modelo configurado en DSH, enviarles mensajes y detenerlos. Quedan juntos en un solo chat y nunca tienen más permisos que él.",
    ),
    (
        Locale::Fr,
        "Claude peut lancer des sous-agents avec n'importe quel modèle configuré dans DSH, leur écrire et les arrêter. Ils restent réunis dans une seule discussion et n'ont jamais plus d'autorisations qu'elle.",
    ),
    (
        Locale::De,
        "Claude kann Subagenten mit jedem in DSH eingerichteten Modell starten, ihnen schreiben und sie stoppen. Sie bleiben zusammen in einem Chat und haben nie mehr Rechte als er.",
    ),
    (
        Locale::Ru,
        "Claude может запускать субагентов с любой моделью, настроенной в DSH, писать им и останавливать их. Они остаются вместе в одном чате, и прав у них не больше, чем у него.",
    ),
    (
        Locale::Pt,
        "O Claude pode iniciar subagentes com qualquer modelo configurado no DSH, enviar mensagens a eles e interrompê-los. Eles ficam juntos em um só chat e nunca têm mais permissões do que ele.",
    ),
];
const SET_UP: Copy = &[
    (
        Locale::En,
        "Claude Code does not know DSH yet. Run this once in a terminal:",
    ),
    (
        Locale::Zh,
        "Claude Code 还不知道 DSH。在终端中运行一次以下命令：",
    ),
    (
        Locale::Ja,
        "Claude Code はまだ DSH を認識していません。ターミナルで一度だけ実行してください：",
    ),
    (
        Locale::Es,
        "Claude Code aún no conoce DSH. Ejecuta esto una vez en un terminal:",
    ),
    (
        Locale::Fr,
        "Claude Code ne connaît pas encore DSH. Exécutez ceci une fois dans un terminal :",
    ),
    (
        Locale::De,
        "Claude Code kennt DSH noch nicht. Führe dies einmal in einem Terminal aus:",
    ),
    (
        Locale::Ru,
        "Claude Code ещё не знает о DSH. Выполните это один раз в терминале:",
    ),
    (
        Locale::Pt,
        "O Claude Code ainda não conhece o DSH. Execute isto uma vez em um terminal:",
    ),
];
const STATE_IN: Copy = &[
    (Locale::En, "Signed in"),
    (Locale::Zh, "已登录"),
    (Locale::Ja, "サインイン済み"),
    (Locale::Es, "Sesión iniciada"),
    (Locale::Fr, "Connecté"),
    (Locale::De, "Angemeldet"),
    (Locale::Ru, "Вход выполнен"),
    (Locale::Pt, "Conectado"),
];
const STATE_OUT: Copy = &[
    (Locale::En, "Not signed in"),
    (Locale::Zh, "未登录"),
    (Locale::Ja, "未サインイン"),
    (Locale::Es, "Sin iniciar sesión"),
    (Locale::Fr, "Non connecté"),
    (Locale::De, "Nicht angemeldet"),
    (Locale::Ru, "Вход не выполнен"),
    (Locale::Pt, "Não conectado"),
];
const ABSENT: Copy = &[
    (Locale::En, "DSH did not find Claude Code on this Mac."),
    (Locale::Zh, "DSH 在这台 Mac 上没有找到 Claude Code"),
    (
        Locale::Ja,
        "この Mac で Claude Code が見つかりませんでした。",
    ),
    (Locale::Es, "DSH no encontró Claude Code en este Mac."),
    (Locale::Fr, "DSH n'a pas trouvé Claude Code sur ce Mac."),
    (
        Locale::De,
        "DSH hat Claude Code auf diesem Mac nicht gefunden.",
    ),
    (Locale::Ru, "DSH не нашёл Claude Code на этом Mac."),
    (Locale::Pt, "O DSH não encontrou o Claude Code neste Mac."),
];
const SIGNED_IN: Copy = &[
    (
        Locale::En,
        "Claude Code keeps the login; DSH never sees it.",
    ),
    (Locale::Zh, "登录信息由 Claude Code 保管，DSH 看不到"),
    (
        Locale::Ja,
        "ログイン情報は Claude Code が保管し、DSH には見えません。",
    ),
    (Locale::Es, "Claude Code guarda el acceso; DSH nunca lo ve."),
    (
        Locale::Fr,
        "Claude Code garde l'accès ; DSH ne le voit jamais.",
    ),
    (
        Locale::De,
        "Claude Code behält die Anmeldung; DSH sieht sie nie.",
    ),
    (
        Locale::Ru,
        "Данные входа хранит Claude Code; DSH их не видит.",
    ),
    (
        Locale::Pt,
        "O Claude Code guarda o acesso; o DSH nunca o vê.",
    ),
];
const SIGNED_OUT: Copy = &[
    (
        Locale::En,
        "Claude Code signs in by itself, in your browser. It keeps the login; DSH never sees it.",
    ),
    (
        Locale::Zh,
        "Claude Code 会在浏览器中自行登录。登录信息由它自己保管，DSH 看不到",
    ),
    (
        Locale::Ja,
        "Claude Code がブラウザーで自らサインインします。ログイン情報は Claude Code が保管し、DSH には見えません。",
    ),
    (
        Locale::Es,
        "Claude Code inicia sesión por sí mismo, en tu navegador. Él guarda el acceso; DSH nunca lo ve.",
    ),
    (
        Locale::Fr,
        "Claude Code se connecte lui-même, dans votre navigateur. Il garde l'accès ; DSH ne le voit jamais.",
    ),
    (
        Locale::De,
        "Claude Code meldet sich selbst an, in deinem Browser. Es behält die Anmeldung; DSH sieht sie nie.",
    ),
    (
        Locale::Ru,
        "Claude Code выполняет вход сам, в вашем браузере. Данные входа хранит он сам; DSH их не видит.",
    ),
    (
        Locale::Pt,
        "O Claude Code entra por conta própria, no seu navegador. Ele guarda o acesso; o DSH nunca o vê.",
    ),
];
const SUBSCRIPTION: Copy = &[
    (Locale::En, "Claude subscription"),
    (Locale::Zh, "Claude 订阅"),
    (Locale::Ja, "Claude のサブスクリプション"),
    (Locale::Es, "Suscripción a Claude"),
    (Locale::Fr, "Abonnement Claude"),
    (Locale::De, "Claude-Abo"),
    (Locale::Ru, "Подписка Claude"),
    (Locale::Pt, "Assinatura do Claude"),
];
const SUBSCRIPTION_ABOUT: Copy = &[
    (Locale::En, "Uses your Pro, Max, Team or Enterprise plan."),
    (Locale::Zh, "使用你的 Pro、Max、Team 或 Enterprise 套餐"),
    (Locale::Ja, "Pro、Max、Team、Enterprise プランを使います。"),
    (Locale::Es, "Usa tu plan Pro, Max, Team o Enterprise."),
    (
        Locale::Fr,
        "Utilise votre forfait Pro, Max, Team ou Enterprise.",
    ),
    (
        Locale::De,
        "Nutzt deinen Pro-, Max-, Team- oder Enterprise-Plan.",
    ),
    (
        Locale::Ru,
        "Использует ваш план Pro, Max, Team или Enterprise.",
    ),
    (Locale::Pt, "Usa seu plano Pro, Max, Team ou Enterprise."),
];
/// Anthropic's name for it, the same in every language.
const CONSOLE: Copy = &[
    (Locale::En, "Anthropic Console"),
    (Locale::Zh, "Anthropic Console"),
    (Locale::Ja, "Anthropic Console"),
    (Locale::Es, "Anthropic Console"),
    (Locale::Fr, "Anthropic Console"),
    (Locale::De, "Anthropic Console"),
    (Locale::Ru, "Anthropic Console"),
    (Locale::Pt, "Anthropic Console"),
];
const CONSOLE_ABOUT: Copy = &[
    (
        Locale::En,
        "Billed as API usage to your Console account, not to a Claude plan.",
    ),
    (
        Locale::Zh,
        "按 API 用量向你的 Console 账户计费，不使用 Claude 套餐",
    ),
    (
        Locale::Ja,
        "Claude のプランではなく、Console アカウントに API 使用量として請求されます。",
    ),
    (
        Locale::Es,
        "Se cobra como uso de la API en tu cuenta de Console, no en un plan de Claude.",
    ),
    (
        Locale::Fr,
        "Facturé comme utilisation de l'API sur votre compte Console, et non sur un forfait Claude.",
    ),
    (
        Locale::De,
        "Wird als API-Nutzung über dein Console-Konto abgerechnet, nicht über einen Claude-Plan.",
    ),
    (
        Locale::Ru,
        "Оплачивается как использование API через аккаунт Console, а не по плану Claude.",
    ),
    (
        Locale::Pt,
        "Cobrado como uso da API na sua conta do Console, não em um plano do Claude.",
    ),
];
const EITHER: Copy = &[
    (
        Locale::En,
        "Either one also counts for Claude Code in the terminal.",
    ),
    (Locale::Zh, "两种登录方式也都对终端中的 Claude Code 生效"),
    (
        Locale::Ja,
        "どちらのサインインも、ターミナルの Claude Code に適用されます。",
    ),
    (
        Locale::Es,
        "Ambas opciones valen también para Claude Code en la terminal.",
    ),
    (
        Locale::Fr,
        "L'un comme l'autre vaut aussi pour Claude Code dans le terminal.",
    ),
    (Locale::De, "Beides gilt auch für Claude Code im Terminal."),
    (
        Locale::Ru,
        "Любой вариант действует и для Claude Code в терминале.",
    ),
    (
        Locale::Pt,
        "Qualquer uma das opções vale também para o Claude Code no terminal.",
    ),
];
const API_BILLED: Copy = &[
    (Locale::En, "API billing"),
    (Locale::Zh, "API 计费"),
    (Locale::Ja, "API 課金"),
    (Locale::Es, "Facturación por API"),
    (Locale::Fr, "Facturation API"),
    (Locale::De, "API-Abrechnung"),
    (Locale::Ru, "Оплата по API"),
    (Locale::Pt, "Cobrança por API"),
];
/// The accounts Claude Code can sign in with, as the Host knows them.
const ACCOUNTS: [(&str, Copy, Copy); 2] = [
    ("subscription", SUBSCRIPTION, SUBSCRIPTION_ABOUT),
    ("console", CONSOLE, CONSOLE_ABOUT),
];
const SIGNING_IN: Copy = &[
    (Locale::En, "Finish signing in on the page in your browser."),
    (Locale::Zh, "请在浏览器页面中完成登录"),
    (
        Locale::Ja,
        "ブラウザーのページでサインインを完了してください。",
    ),
    (
        Locale::Es,
        "Termina de iniciar sesión en la página de tu navegador.",
    ),
    (
        Locale::Fr,
        "Terminez la connexion sur la page de votre navigateur.",
    ),
    (
        Locale::De,
        "Schließe die Anmeldung auf der Seite in deinem Browser ab.",
    ),
    (Locale::Ru, "Завершите вход на странице в браузере."),
    (Locale::Pt, "Conclua o acesso na página do seu navegador."),
];
const NOT_SIGNED_IN: Copy = &[
    (Locale::En, "Signing in did not finish. Try again."),
    (Locale::Zh, "登录未完成，请重试"),
    (
        Locale::Ja,
        "サインインが完了しませんでした。もう一度お試しください。",
    ),
    (
        Locale::Es,
        "El inicio de sesión no terminó. Inténtalo de nuevo.",
    ),
    (Locale::Fr, "La connexion n'a pas abouti. Réessayez."),
    (
        Locale::De,
        "Die Anmeldung wurde nicht abgeschlossen. Versuche es noch einmal.",
    ),
    (Locale::Ru, "Вход не завершён. Попробуйте ещё раз."),
    (Locale::Pt, "O acesso não foi concluído. Tente novamente."),
];
const SIGN_IN: Copy = &[
    (Locale::En, "Sign in"),
    (Locale::Zh, "登录"),
    (Locale::Ja, "サインイン"),
    (Locale::Es, "Iniciar sesión"),
    (Locale::Fr, "Se connecter"),
    (Locale::De, "Anmelden"),
    (Locale::Ru, "Войти"),
    (Locale::Pt, "Entrar"),
];
const CANCEL: Copy = &[
    (Locale::En, "Cancel"),
    (Locale::Zh, "取消"),
    (Locale::Ja, "キャンセル"),
    (Locale::Es, "Cancelar"),
    (Locale::Fr, "Annuler"),
    (Locale::De, "Abbrechen"),
    (Locale::Ru, "Отмена"),
    (Locale::Pt, "Cancelar"),
];
const COPY: Copy = &[
    (Locale::En, "Copy"),
    (Locale::Zh, "复制"),
    (Locale::Ja, "コピー"),
    (Locale::Es, "Copiar"),
    (Locale::Fr, "Copier"),
    (Locale::De, "Kopieren"),
    (Locale::Ru, "Копировать"),
    (Locale::Pt, "Copiar"),
];
const COPIED: Copy = &[
    (Locale::En, "Copied"),
    (Locale::Zh, "已复制"),
    (Locale::Ja, "コピーしました"),
    (Locale::Es, "Copiado"),
    (Locale::Fr, "Copié"),
    (Locale::De, "Kopiert"),
    (Locale::Ru, "Скопировано"),
    (Locale::Pt, "Copiado"),
];
const FAILED: Copy = &[
    (Locale::En, "This setting could not be changed. Try again."),
    (Locale::Zh, "无法更改此设置，请重试"),
    (
        Locale::Ja,
        "この設定を変更できませんでした。もう一度お試しください。",
    ),
    (
        Locale::Es,
        "No se pudo cambiar este ajuste. Inténtalo de nuevo.",
    ),
    (Locale::Fr, "Ce réglage n'a pas pu être modifié. Réessayez."),
    (
        Locale::De,
        "Diese Einstellung konnte nicht geändert werden. Versuche es noch einmal.",
    ),
    (
        Locale::Ru,
        "Не удалось изменить эту настройку. Попробуйте ещё раз.",
    ),
    (
        Locale::Pt,
        "Não foi possível alterar esta configuração. Tente novamente.",
    ),
];
const SIGN_OUT: Copy = &[
    (Locale::En, "Sign out"),
    (Locale::Zh, "退出登录"),
    (Locale::Ja, "サインアウト"),
    (Locale::Es, "Cerrar sesión"),
    (Locale::Fr, "Se déconnecter"),
    (Locale::De, "Abmelden"),
    (Locale::Ru, "Выйти"),
    (Locale::Pt, "Sair"),
];
const SIGN_OUT_TITLE: Copy = &[
    (Locale::En, "Sign out of Claude Code?"),
    (Locale::Zh, "退出 Claude Code？"),
    (Locale::Ja, "Claude Code からサインアウトしますか？"),
    (Locale::Es, "¿Cerrar sesión en Claude Code?"),
    (Locale::Fr, "Se déconnecter de Claude Code ?"),
    (Locale::De, "Von Claude Code abmelden?"),
    (Locale::Ru, "Выйти из Claude Code?"),
    (Locale::Pt, "Sair do Claude Code?"),
];
const SIGN_OUT_ABOUT: Copy = &[
    (
        Locale::En,
        "This signs Claude Code out on this whole Mac, also in the terminal. Your chats stay, but Claude answers in them only after you sign in again.",
    ),
    (
        Locale::Zh,
        "这会在整台 Mac 上退出 Claude Code，包括终端。你的对话会保留，但重新登录后 Claude 才能继续回复",
    ),
    (
        Locale::Ja,
        "この Mac 全体で Claude Code からサインアウトします。ターミナルも含まれます。チャットは残りますが、Claude が返信できるのは再度サインインした後です。",
    ),
    (
        Locale::Es,
        "Se cerrará la sesión de Claude Code en todo este Mac, también en la terminal. Tus chats se conservan, pero Claude solo responderá cuando vuelvas a iniciar sesión.",
    ),
    (
        Locale::Fr,
        "Claude Code sera déconnecté sur l'ensemble de ce Mac, y compris dans le terminal. Vos discussions restent, mais Claude n'y répondra qu'après une nouvelle connexion.",
    ),
    (
        Locale::De,
        "Das meldet Claude Code auf diesem ganzen Mac ab, auch im Terminal. Deine Chats bleiben, aber Claude antwortet dort erst wieder, wenn du dich neu anmeldest.",
    ),
    (
        Locale::Ru,
        "Выход из Claude Code выполнится на всём этом Mac, в том числе в терминале. Чаты сохранятся, но Claude ответит в них только после нового входа.",
    ),
    (
        Locale::Pt,
        "Isso encerra a sessão do Claude Code neste Mac inteiro, inclusive no terminal. Suas conversas ficam, mas o Claude só responde nelas depois que você entrar de novo.",
    ),
];
const NOT_SIGNED_OUT: Copy = &[
    (
        Locale::En,
        "Claude Code is still signed in. Its settings may hold a key of their own.",
    ),
    (
        Locale::Zh,
        "Claude Code 仍处于登录状态，其设置中可能有单独的密钥",
    ),
    (
        Locale::Ja,
        "Claude Code はまだサインインしています。設定に別のキーがある可能性があります。",
    ),
    (
        Locale::Es,
        "Claude Code sigue con la sesión iniciada. Puede que sus ajustes tengan una clave propia.",
    ),
    (
        Locale::Fr,
        "Claude Code est toujours connecté. Ses réglages contiennent peut-être leur propre clé.",
    ),
    (
        Locale::De,
        "Claude Code ist noch angemeldet. In seinen Einstellungen steht vielleicht ein eigener Schlüssel.",
    ),
    (
        Locale::Ru,
        "Claude Code всё ещё авторизован. Возможно, в его настройках указан отдельный ключ.",
    ),
    (
        Locale::Pt,
        "O Claude Code continua conectado. As configurações dele podem ter uma chave própria.",
    ),
];
const SERVER_IN: Copy = &[
    (
        Locale::En,
        "Claude Code has the MCP server “{name}”. Turning this off removes it.",
    ),
    (
        Locale::Zh,
        "Claude Code 中有 MCP 服务器“{name}”，关闭此开关会将其移除",
    ),
    (
        Locale::Ja,
        "Claude Code に MCP サーバー「{name}」があります。オフにすると削除されます。",
    ),
    (
        Locale::Es,
        "Claude Code tiene el servidor MCP «{name}». Al desactivar esto, se elimina.",
    ),
    (
        Locale::Fr,
        "Claude Code a le serveur MCP « {name} ». Le désactiver ici le supprime.",
    ),
    (
        Locale::De,
        "Claude Code hat den MCP-Server „{name}“. Ausschalten entfernt ihn.",
    ),
    (
        Locale::Ru,
        "В Claude Code есть MCP-сервер «{name}». При выключении он удаляется.",
    ),
    (
        Locale::Pt,
        "O Claude Code tem o servidor MCP “{name}”. Desativar isto o remove.",
    ),
];
const SERVER_OUT: Copy = &[
    (Locale::En, "Claude Code has no MCP server from DSH."),
    (Locale::Zh, "Claude Code 中没有来自 DSH 的 MCP 服务器"),
    (
        Locale::Ja,
        "Claude Code に DSH の MCP サーバーはありません。",
    ),
    (
        Locale::Es,
        "Claude Code no tiene ningún servidor MCP de DSH.",
    ),
    (Locale::Fr, "Claude Code n'a aucun serveur MCP de DSH."),
    (Locale::De, "Claude Code hat keinen MCP-Server von DSH."),
    (Locale::Ru, "В Claude Code нет MCP-сервера от DSH."),
    (
        Locale::Pt,
        "O Claude Code não tem nenhum servidor MCP do DSH.",
    ),
];
const SERVER_LEFT: Copy = &[
    (
        Locale::En,
        "Claude Code still lists the MCP server “{name}”, but it no longer works.",
    ),
    (
        Locale::Zh,
        "Claude Code 中仍列有 MCP 服务器“{name}”，但它已不再工作",
    ),
    (
        Locale::Ja,
        "Claude Code に MCP サーバー「{name}」がまだ残っていますが、もう動作しません。",
    ),
    (
        Locale::Es,
        "Claude Code aún muestra el servidor MCP «{name}», pero ya no funciona.",
    ),
    (
        Locale::Fr,
        "Claude Code affiche encore le serveur MCP « {name} », mais il ne fonctionne plus.",
    ),
    (
        Locale::De,
        "Claude Code führt den MCP-Server „{name}“ noch auf, er funktioniert aber nicht mehr.",
    ),
    (
        Locale::Ru,
        "В Claude Code всё ещё указан MCP-сервер «{name}», но он больше не работает.",
    ),
    (
        Locale::Pt,
        "O Claude Code ainda lista o servidor MCP “{name}”, mas ele não funciona mais.",
    ),
];
const REMOVE: Copy = &[
    (Locale::En, "Remove"),
    (Locale::Zh, "移除"),
    (Locale::Ja, "削除"),
    (Locale::Es, "Eliminar"),
    (Locale::Fr, "Supprimer"),
    (Locale::De, "Entfernen"),
    (Locale::Ru, "Удалить"),
    (Locale::Pt, "Remover"),
];

/// Whether this window can reach the switch. A browser page cannot.
pub(super) const OFFERED: bool = cfg!(target_os = "macos");

#[derive(Default)]
pub(super) struct ClaudeCode {
    /// `None` until the Host has answered.
    on: Option<bool>,
    /// What the Host found out about Claude Code; `None` while it is asking.
    installed: Option<bool>,
    signed_in: Option<bool>,
    /// The shortened address and the plan, where Claude Code names them.
    account: Option<SharedString>,
    plan: Option<SharedString>,
    /// Claude is paid as API usage and not by a plan.
    api_billed: bool,
    connected: Option<bool>,
    /// What DSH is called in Claude Code's list of MCP servers.
    entry: SharedString,
    signing_in: bool,
    not_signed_in: bool,
    not_signed_out: bool,
    /// The dialog that asks before signing out is open.
    leaving: bool,
    pub(super) usage: usage::Usage,
    command: SharedString,
    copied: bool,
    failed: bool,
    /// A change is on its way.
    busy: bool,
    /// Counts the requests; only the answer to the latest one counts.
    round: usize,
}

impl ClaudeCode {
    fn answered(&mut self, round: usize, answer: Option<&Value>) {
        if round != self.round {
            return;
        }
        self.failed = answer.is_none();
        if let Some(answer) = answer {
            let before = (self.signed_in, self.account.clone(), self.api_billed);
            let installed = self.installed;
            self.on = answer["on"].as_bool();
            self.installed = answer["installed"].as_bool();
            self.signed_in = answer["signedIn"].as_bool();
            let text = |key: &str| answer[key].as_str().map(|text| text.to_owned().into());
            self.account = text("account");
            self.plan = text("plan");
            self.api_billed = answer["apiBilled"] == true;
            self.connected = answer["connected"].as_bool();
            self.signing_in = answer["signingIn"] == true;
            self.not_signed_in = answer["notSignedIn"] == true;
            self.not_signed_out = answer["notSignedOut"] == true;
            self.entry = text("entry").unwrap_or_default();
            let changed = before != (self.signed_in, self.account.clone(), self.api_billed);
            let no_plan = self.installed == Some(false) || self.signed_in == Some(false) || self.api_billed;
            if (changed && (before.0.is_some() || no_plan)) || (installed != self.installed && no_plan) {
                self.usage.forget();
            } else if changed {
                // The first known account can use the cached figures until the Host reports otherwise.
                self.usage.wanted = true;
            }
            self.command = answer["command"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
                .into();
        }
    }

    /// The command is for a Claude Code that DSH could not be added to.
    fn asks_for_command(&self) -> bool {
        self.on == Some(true)
            && !self.busy
            && self.connected != Some(true)
            && self.installed.is_some()
    }
}

pub(super) fn nav_label(_: &App) -> SharedString {
    NAME.into()
}

#[cfg(not(target_arch = "wasm32"))]
async fn ask(request: Value) -> Option<Value> {
    let body = request.to_string().into_bytes();
    let (status, text) = transport::post_bytes(API, "application/json", body)
        .await
        .ok()?;
    (status == 200)
        .then(|| serde_json::from_str(&text).ok())
        .flatten()
}

#[cfg(target_arch = "wasm32")]
async fn ask(_: Value) -> Option<Value> {
    None
}

impl Hero {
    pub(super) fn load_claude_code(&mut self, window: &Window, cx: &mut Context<Self>) {
        let state = &mut self.settings.claude_code;
        state.copied = false;
        state.leaving = false;
        state.usage.wanted = true;
        self.ask_claude_code(&[json!({}), json!({ "do": "look" })], window, cx);
    }

    fn change_claude_code(&mut self, request: Value, window: &Window, cx: &mut Context<Self>) {
        self.settings.claude_code.busy = true;
        self.ask_claude_code(&[request], window, cx);
    }

    /// Sends `requests` one after the other, and then asks how the sign-in goes
    /// for as long as one runs and this page is shown.
    fn ask_claude_code(&mut self, requests: &[Value], window: &Window, cx: &mut Context<Self>) {
        let state = &mut self.settings.claude_code;
        state.round += 1;
        let round = state.round;
        let mut requests = requests.to_vec().into_iter();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let next = requests.next();
                let answer = ask(next.unwrap_or_else(|| json!({}))).await;
                let more = requests.len() > 0;
                let again = this.update_in(cx, |hero, window, cx| {
                    let shown = hero.shows_claude_code();
                    let state = &mut hero.settings.claude_code;
                    let prior_usage = state.usage.round();
                    state.answered(round, answer.as_ref());
                    if round == state.round && !more {
                        state.busy = false;
                    }
                    let invalidated = prior_usage != state.usage.round();
                    let read = state.usage.wanted && state.signed_in == Some(true) && !state.api_billed && shown;
                    if invalidated {
                        hero.claude_usage_expiry = None;
                        hero.sync_composer(window, cx);
                        hero.save_sidebar_snapshot(cx);
                    }
                    if read {
                        hero.read_claude_usage(false, window, cx);
                    }
                    let state = &hero.settings.claude_code;
                    cx.notify();
                    round == state.round && (more || (state.signing_in && shown))
                });
                if !again.unwrap_or(false) {
                    return;
                }
                if !more {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
            }
        })
        .detach();
    }

    pub(super) fn claude_code_section(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let server = self.claude_server_line(cx);
        let usage = self.claude_usage_card(cx);
        let p = cx.theme().palette;
        let words = |text: SharedString| words(text, cx);
        let error = |text: SharedString| words(text).text_color(p.alias_state_error_primary);
        let card = |cx: &App| frame(cx).py(px(10.)).gap(px(6.));
        let top = || {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .min_h(px(32.))
        };
        let state = &self.settings.claude_code;

        let (heading, about) = match (state.installed, state.signed_in, state.signing_in) {
            (Some(false), ..) => (NAME.into(), ABSENT),
            (_, _, true) => (local_copy(STATE_OUT, cx), SIGNING_IN),
            (_, Some(true), _) => {
                let account = state.account.clone();
                (
                    account.unwrap_or_else(|| local_copy(STATE_IN, cx)),
                    SIGNED_IN,
                )
            }
            (_, Some(false), _) => (local_copy(STATE_OUT, cx), SIGNED_OUT),
            (_, None, _) => (super::codex::t(cx, "accountLoading").into(), SIGNED_IN),
        };
        let action = match (state.signing_in, state.signed_in) {
            (true, _) => Some((CANCEL, "cancel")),
            (_, Some(true)) => Some((SIGN_OUT, "sign-out")),
            _ => None,
        };
        let plan = match (state.api_billed, &state.plan) {
            (true, _) => Some(local_copy(API_BILLED, cx)),
            (false, plan) => plan.as_ref().map(|plan| plan_name(plan)),
        };
        let plan = plan.filter(|_| state.signed_in == Some(true));
        let choosing = state.signed_in == Some(false) && !state.signing_in;
        let account = card(cx)
            .child(
                top()
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.))
                            .child(title(heading).truncate())
                            .children(plan.map(|plan| {
                                div()
                                    .flex_none()
                                    .px(px(6.))
                                    .rounded(px(5.))
                                    .bg(p.alias_bg_module_platform)
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .text_color(p.alias_label_secondary)
                                    .child(plan)
                            })),
                    )
                    .children(action.map(|(label, step)| {
                        let act = cx.listener(move |hero, _: &ClickEvent, window, cx| {
                            if step == "sign-out" {
                                hero.settings.claude_code.leaving = true;
                                cx.notify();
                            } else {
                                hero.change_claude_code(json!({ "do": step }), window, cx);
                            }
                        });
                        plain_button(
                            "claude-code-account",
                            local_copy(label, cx),
                            (!state.busy).then_some(act),
                            cx,
                        )
                        .flex_none()
                    })),
            )
            .child(words(local_copy(about, cx)))
            .when(choosing, |card| {
                card.children(ACCOUNTS.map(|account| self.claude_account_row(account, cx)))
                    .child(words(local_copy(EITHER, cx)))
            })
            .when(state.not_signed_in && !state.signing_in, |card| {
                card.child(error(local_copy(NOT_SIGNED_IN, cx)))
            })
            .when(
                state.not_signed_out && state.signed_in == Some(true),
                |card| card.child(error(local_copy(NOT_SIGNED_OUT, cx))),
            );

        let owner = cx.weak_entity();
        let switch = switch_control(
            "claude-code-tasks",
            state.on == Some(true),
            state.on.is_none() || state.busy,
            move |next, window, cx| {
                let _ = owner.update(cx, |hero, cx| {
                    hero.change_claude_code(json!({ "do": "switch", "on": next }), window, cx);
                });
            },
            cx,
        );
        let set_up = state.asks_for_command().then(|| {
            let command = state.command.clone();
            let copied = command.clone();
            let label = local_copy(if state.copied { COPIED } else { COPY }, cx);
            let copy = cx.listener(move |hero, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.to_string()));
                hero.settings.claude_code.copied = true;
                cx.notify();
            });
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .pt(px(4.))
                .child(words(local_copy(SET_UP, cx)))
                .child(
                    div()
                        .min_w_0()
                        .p(px(12.))
                        .rounded(px(radius::MD))
                        .bg(p.alias_markdown_code_block)
                        .font_family(cx.theme().typography.code_family.clone())
                        .text_size(px(12.))
                        .line_height(px(20.))
                        .child(command),
                )
                .child(
                    div()
                        .flex()
                        .child(plain_button("claude-code-copy", label, Some(copy), cx)),
                )
        });
        let subagents = card(cx)
            .child(
                top()
                    .child(title(local_copy(TITLE, cx)).flex_1().min_w_0())
                    .child(switch),
            )
            .child(words(local_copy(ABOUT, cx)))
            .children(server)
            .when(state.failed, |card| {
                card.child(error(local_copy(FAILED, cx)))
            })
            .children(set_up);
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(
                div()
                    .flex_none()
                    .h(px(34.))
                    .pb(px(6.))
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(NAME),
            )
            .child(account)
            .children(usage)
            .child(subagents)
    }

    /// One account to sign in with, and what it costs.
    fn claude_account_row(
        &self,
        (with, name, about): (&'static str, Copy, Copy),
        cx: &Context<Self>,
    ) -> Div {
        let sign_in = cx.listener(move |hero, _: &ClickEvent, window, cx| {
            hero.change_claude_code(json!({ "do": "sign-in", "with": with }), window, cx);
        });
        let p = cx.theme().palette;
        let text = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child(local_copy(name, cx)),
            )
            .child(words(local_copy(about, cx), cx));
        let button = plain_button(
            format!("claude-code-{with}"),
            local_copy(SIGN_IN, cx),
            (!self.settings.claude_code.busy).then_some(sign_in),
            cx,
        );
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .pt(px(8.))
            .mt(px(2.))
            .border_t_1()
            .border_color(p.alias_border_l2)
            .child(text)
            .child(button.flex_none())
    }

    /// Whether Claude Code has DSH's MCP server, and the way to take it out
    /// where the switch is off already.
    fn claude_server_line(&self, cx: &mut Context<Self>) -> Option<Div> {
        let state = &self.settings.claude_code;
        let (dot, text) = match (state.on?, state.connected?) {
            (true, true) => (StateDotState::Done, SERVER_IN),
            (false, false) => (StateDotState::Idle, SERVER_OUT),
            (false, true) => (StateDotState::Warning, SERVER_LEFT),
            // The command below says it.
            (true, false) => return None,
        };
        let remove = (dot == StateDotState::Warning).then(|| {
            let act = cx.listener(|hero, _: &ClickEvent, window, cx| {
                hero.change_claude_code(json!({ "do": "switch", "on": false }), window, cx);
            });
            let act = (!state.busy).then_some(act);
            plain_button("claude-code-remove", local_copy(REMOVE, cx), act, cx).flex_none()
        });
        let text = local_copy(text, cx).replace("{name}", &state.entry);
        let dot = state_dot(
            dot,
            None,
            StateDotAppearance::Dot,
            crate::platform::reduced_motion(),
            "claude-code-server",
            cx,
        );
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_none().child(dot))
                .child(words(text.into(), cx).flex_1().min_w_0())
                .children(remove),
        )
    }

    /// Asks before Claude Code is signed out everywhere on this Mac.
    pub(super) fn claude_sign_out_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.settings.claude_code.leaving || !self.shows_claude_code() {
            return None;
        }
        // Focus the dialog, not its button; Escape then closes it alone.
        let focus = window.use_keyed_state("claude-sign-out", cx, |window, cx| {
            let handle = cx.focus_handle();
            handle.focus(window);
            handle
        });
        let owner = cx.weak_entity();
        let close = Rc::new(move |sign_out: bool, window: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |hero, cx| {
                hero.settings.claude_code.leaving = false;
                hero.settings.focus.focus(window);
                if sign_out {
                    hero.change_claude_code(json!({ "do": "sign-out" }), window, cx);
                }
                cx.notify();
            });
        });
        let choice = |id: &'static str, label: Copy, kind, sign_out: bool| {
            let close = close.clone();
            let act = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                close(sign_out, window, cx);
            };
            let label = local_copy(label, cx).to_string();
            button(id, kind, ButtonSize::Medium, label, Some(act), cx)
        };
        let footer = div()
            .flex()
            .justify_end()
            .gap(px(8.))
            .child(choice("claude-stay", CANCEL, ButtonKind::Outline, false))
            .child(choice("claude-leave", SIGN_OUT, ButtonKind::Primary, true));
        let props = ModalProps {
            title: local_copy(SIGN_OUT_TITLE, cx).to_string(),
            description: Some(local_copy(SIGN_OUT_ABOUT, cx).to_string()),
            close_label: Some(local_copy(CANCEL, cx).to_string()),
            width: Some(440.),
            ..ModalProps::default()
        };
        let dismiss = Rc::new(move |window: &mut Window, cx: &mut App| close(false, window, cx));
        Some(
            modal(&props, None, Some(footer.into_any_element()), dismiss, cx)
                .track_focus(focus.read(cx))
                .tab_group()
                .into_any_element(),
        )
    }
}

fn title(text: SharedString) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(22.))
        .font_weight(FontWeight::MEDIUM)
        .child(text)
}

fn words(text: SharedString, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(text)
}

/// `max` as `Max`: Claude Code names plans in lower case.
fn plan_name(plan: &str) -> SharedString {
    let mut letters = plan.chars();
    let first = letters.next().map(char::to_uppercase);
    first
        .into_iter()
        .flatten()
        .chain(letters)
        .collect::<String>()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_answer_to_the_latest_request_counts() {
        let mut state = ClaudeCode {
            round: 2,
            ..ClaudeCode::default()
        };
        state.answered(1, Some(&json!({ "on": false })));
        assert_eq!(state.on, None);
        state.answered(
            2,
            Some(
                &json!({ "on": true, "signedIn": true, "signingIn": false, "account": "s•••y@b.c", "plan": "max" }),
            ),
        );
        assert_eq!(
            (state.on, state.signed_in, state.signing_in),
            (Some(true), Some(true), false)
        );
        assert_eq!(state.account, Some("s•••y@b.c".into()));
        assert_eq!(
            state.plan.as_ref().map(|plan| plan_name(plan)),
            Some("Max".into())
        );
        state.answered(2, None);
        assert_eq!((state.on, state.failed), (Some(true), true));
    }

    #[test]
    fn another_account_has_its_usage_read_anew() {
        let mut state = ClaudeCode::default();
        let mut read_anew = |signed_in: bool, account: &str, api_billed: bool| {
            state.usage.wanted = false;
            let answer =
                json!({ "signedIn": signed_in, "account": account, "apiBilled": api_billed });
            state.answered(0, Some(&answer));
            state.usage.wanted
        };
        assert!(read_anew(true, "a", false));
        assert!(!read_anew(true, "a", false));
        assert!(read_anew(true, "b", false));
        // The same address, now with the Console.
        assert!(read_anew(true, "b", true));
        assert!(read_anew(false, "b", false));
    }

    #[test]
    fn the_command_is_shown_only_where_adding_dsh_did_not_work() {
        let mut state = ClaudeCode::default();
        let mut shown = |on: bool, installed: Value, connected: Value| {
            let answer = json!({ "on": on, "installed": installed, "connected": connected, "command": "claude" });
            state.answered(0, Some(&answer));
            state.asks_for_command()
        };
        assert!(!shown(false, json!(true), json!(false)));
        // Not asked yet.
        assert!(!shown(true, Value::Null, Value::Null));
        assert!(!shown(true, json!(true), json!(true)));
        assert!(shown(true, json!(true), json!(false)));
        assert!(shown(true, json!(false), Value::Null));
    }

    #[test]
    fn every_text_is_there_in_every_language() {
        let tables = [
            TITLE,
            ABOUT,
            SET_UP,
            STATE_IN,
            STATE_OUT,
            ABSENT,
            SIGNED_IN,
            SIGNED_OUT,
            SUBSCRIPTION,
            SUBSCRIPTION_ABOUT,
            CONSOLE,
            CONSOLE_ABOUT,
            EITHER,
            API_BILLED,
            SIGNING_IN,
            NOT_SIGNED_IN,
            SIGN_IN,
            CANCEL,
            COPY,
            COPIED,
            FAILED,
            SIGN_OUT,
            SIGN_OUT_TITLE,
            SIGN_OUT_ABOUT,
            NOT_SIGNED_OUT,
            SERVER_IN,
            SERVER_OUT,
            SERVER_LEFT,
            REMOVE,
        ];
        for table in tables.iter().chain(&usage::TABLES) {
            assert_eq!(table.len(), 8);
            let named = table.iter().filter(|(_, text)| text.contains('{'));
            assert!([0, 8].contains(&named.count()), "{}", table[0].1);
        }
    }
}
