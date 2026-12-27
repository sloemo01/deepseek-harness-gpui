//! Session auto-resume's recovery card (0.3.0-rc.3 `RecoveryCard.tsx`): asks which
//! Sessions a restart interrupted should continue, then shows their progress and each
//! unclosed report of an earlier restart. The view arrives on `sessionAutoResume/watch`.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_primitives::units::u131b::{StateDotAppearance, StateDotState, state_dot};
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button, checkbox_mixed};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::transport::Mux;

use super::Hero;

/// Oracle `SessionAutoResumeStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Status {
    AwaitingDecision,
    Queued,
    Resuming,
    Resumed,
    Failed,
}

/// Oracle `SessionAutoResumeItem` and `SessionAutoResumeReportItem`.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// Oracle `SessionAutoResumeEarlierRun`.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EarlierRun {
    pub run_id: String,
    pub started_at: f64,
    pub items: Vec<Item>,
}

/// Oracle `SessionAutoResumePreviousRun`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum PreviousRun {
    Settled,
    Unsettled,
}

/// Oracle `SessionAutoResumeView`: one whole frame of the `watch` stream.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct View {
    pub previous_run: PreviousRun,
    pub selection_limit: usize,
    pub items: Vec<Item>,
    pub earlier_runs: Vec<EarlierRun>,
}

/// Oracle `SessionAutoResumeDecision`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Decision {
    pub resume: Vec<String>,
    pub dismiss: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acknowledge: Vec<String>,
}

/// rc.3 `client/locales.ts`, all eight dictionaries verbatim.
const COPY: &[(&str, &str, &str)] = &[
    ("zh", "panel.label", "会话恢复"),
    ("zh", "ask.heading.one", "{count} 个会话因重启中断"),
    ("zh", "ask.heading.other", "{count} 个会话因重启中断"),
    ("zh", "ask.hint.settled", "继续时会告知模型发生过重启"),
    ("zh", "ask.hint.unsettled", "上次启动后很快就退出了，因此没有自动继续会话。请选择要继续的会话"),
    ("zh", "ask.resume", "继续所选（{count}）"),
    ("zh", "ask.selectAll", "全选"),
    ("zh", "ask.bulkHint", "会话较多，只能全部继续或全部不继续"),
    ("zh", "ask.resumeAll", "全部继续"),
    ("zh", "ask.dismiss", "全部不继续"),
    ("zh", "progress.running", "正在继续会话 {done}/{total}"),
    ("zh", "progress.done.one", "已继续 {count} 个会话"),
    ("zh", "progress.done.other", "已继续 {count} 个会话"),
    ("zh", "progress.partial", "已继续 {resumed}/{total} 个会话，{failed} 个失败"),
    ("zh", "progress.close", "关闭"),
    ("zh", "earlier.title", "{time} 重启后的恢复"),
    ("zh", "status.queued", "等待中"),
    ("zh", "status.resuming", "正在继续"),
    ("zh", "status.resumed", "已继续"),
    ("zh", "status.failed", "继续失败"),
    ("zh", "failure.session/agent-busy", "会话正忙，请稍后再继续"),
    ("zh", "failure.session/writer-held", "另一个应用实例正在使用此会话"),
    ("zh", "failure.SESSION_AUTO_RESUME_UNFLUSHED", "继续消息可能未保存"),
    ("zh", "failure.other", "无法继续：{message}"),
    ("zh", "session.untitled", "未命名会话"),
    ("zh", "session.open", "打开会话：{title}"),
    ("en", "panel.label", "Session recovery"),
    ("en", "ask.heading.one", "{count} session was interrupted by a restart"),
    ("en", "ask.heading.other", "{count} sessions were interrupted by a restart"),
    ("en", "ask.hint.settled", "The model in each continued session is told about the restart."),
    (
        "en",
        "ask.hint.unsettled",
        "The app quit soon after it last started, so sessions were not continued automatically. Choose which to continue.",
    ),
    ("en", "ask.resume", "Continue selected ({count})"),
    ("en", "ask.selectAll", "Select all"),
    ("en", "ask.bulkHint", "With this many sessions, you can only continue all or none."),
    ("en", "ask.resumeAll", "Continue all"),
    ("en", "ask.dismiss", "Don't continue"),
    ("en", "progress.running", "Continuing sessions {done}/{total}"),
    ("en", "progress.done.one", "Continued {count} session"),
    ("en", "progress.done.other", "Continued {count} sessions"),
    ("en", "progress.partial", "{resumed} of {total} sessions continued, {failed} failed"),
    ("en", "progress.close", "Close"),
    ("en", "earlier.title", "Restart at {time}"),
    ("en", "status.queued", "Waiting"),
    ("en", "status.resuming", "Continuing"),
    ("en", "status.resumed", "Continued"),
    ("en", "status.failed", "Failed"),
    ("en", "failure.session/agent-busy", "The session is busy. Try continuing it later."),
    ("en", "failure.session/writer-held", "Another instance of the app is using this session."),
    ("en", "failure.SESSION_AUTO_RESUME_UNFLUSHED", "The continuation message may not have been saved."),
    ("en", "failure.other", "Could not continue: {message}"),
    ("en", "session.untitled", "Untitled session"),
    ("en", "session.open", "Open session: {title}"),
    ("ja", "panel.label", "セッションの復旧"),
    ("ja", "ask.heading.one", "再起動により {count} 件のセッションが中断されました"),
    ("ja", "ask.heading.other", "再起動により {count} 件のセッションが中断されました"),
    ("ja", "ask.hint.settled", "続行したセッションでは、再起動があったことをモデルに伝えます。"),
    (
        "ja",
        "ask.hint.unsettled",
        "前回アプリが起動後すぐに終了したため、セッションを自動で続行しませんでした。続行するセッションを選んでください。",
    ),
    ("ja", "ask.resume", "選択したセッションを続行（{count}）"),
    ("ja", "ask.selectAll", "すべて選択"),
    ("ja", "ask.bulkHint", "セッションが多いため、すべて続行するか、すべて続行しないかのどちらかのみ選べます。"),
    ("ja", "ask.resumeAll", "すべて続行"),
    ("ja", "ask.dismiss", "続行しない"),
    ("ja", "progress.running", "セッションを続行しています {done}/{total}"),
    ("ja", "progress.done.one", "{count} 件のセッションを続行しました"),
    ("ja", "progress.done.other", "{count} 件のセッションを続行しました"),
    ("ja", "progress.partial", "{total} 件中 {resumed} 件のセッションを続行し、{failed} 件が失敗しました"),
    ("ja", "progress.close", "閉じる"),
    ("ja", "earlier.title", "{time} の再起動"),
    ("ja", "status.queued", "待機中"),
    ("ja", "status.resuming", "続行中"),
    ("ja", "status.resumed", "続行済み"),
    ("ja", "status.failed", "失敗"),
    ("ja", "failure.session/agent-busy", "セッションは処理中です。後でもう一度続行してください。"),
    ("ja", "failure.session/writer-held", "アプリの別のインスタンスがこのセッションを使用しています。"),
    ("ja", "failure.SESSION_AUTO_RESUME_UNFLUSHED", "続行メッセージが保存されていない可能性があります。"),
    ("ja", "failure.other", "続行できませんでした：{message}"),
    ("ja", "session.untitled", "無題のセッション"),
    ("ja", "session.open", "セッションを開く：{title}"),
    ("es", "panel.label", "Recuperación de sesiones"),
    ("es", "ask.heading.one", "{count} sesión se interrumpió por un reinicio"),
    ("es", "ask.heading.other", "{count} sesiones se interrumpieron por un reinicio"),
    ("es", "ask.hint.settled", "En cada sesión que se continúe, se informa al modelo del reinicio."),
    (
        "es",
        "ask.hint.unsettled",
        "La aplicación se cerró poco después de iniciarse la última vez, así que las sesiones no se continuaron automáticamente. Elija cuáles continuar.",
    ),
    ("es", "ask.resume", "Continuar las seleccionadas ({count})"),
    ("es", "ask.selectAll", "Seleccionar todas"),
    ("es", "ask.bulkHint", "Con tantas sesiones, solo puede continuar todas o ninguna."),
    ("es", "ask.resumeAll", "Continuar todas"),
    ("es", "ask.dismiss", "No continuar"),
    ("es", "progress.running", "Continuando sesiones {done}/{total}"),
    ("es", "progress.done.one", "{count} sesión continuada"),
    ("es", "progress.done.other", "{count} sesiones continuadas"),
    ("es", "progress.partial", "{resumed} de {total} sesiones continuadas, {failed} con error"),
    ("es", "progress.close", "Cerrar"),
    ("es", "earlier.title", "Reinicio del {time}"),
    ("es", "status.queued", "En espera"),
    ("es", "status.resuming", "Continuando"),
    ("es", "status.resumed", "Continuada"),
    ("es", "status.failed", "Error"),
    ("es", "failure.session/agent-busy", "La sesión está ocupada. Intente continuarla más tarde."),
    ("es", "failure.session/writer-held", "Otra instancia de la aplicación está usando esta sesión."),
    ("es", "failure.SESSION_AUTO_RESUME_UNFLUSHED", "Es posible que el mensaje de continuación no se haya guardado."),
    ("es", "failure.other", "No se pudo continuar: {message}"),
    ("es", "session.untitled", "Sesión sin título"),
    ("es", "session.open", "Abrir sesión: {title}"),
    ("fr", "panel.label", "Récupération des sessions"),
    ("fr", "ask.heading.one", "{count} session a été interrompue par un redémarrage"),
    ("fr", "ask.heading.other", "{count} sessions ont été interrompues par un redémarrage"),
    ("fr", "ask.hint.settled", "Dans chaque session poursuivie, le modèle est informé du redémarrage."),
    (
        "fr",
        "ask.hint.unsettled",
        "L’application s’est fermée peu après son dernier démarrage, les sessions n’ont donc pas été poursuivies automatiquement. Choisissez celles à poursuivre.",
    ),
    ("fr", "ask.resume", "Poursuivre la sélection ({count})"),
    ("fr", "ask.selectAll", "Tout sélectionner"),
    (
        "fr",
        "ask.bulkHint",
        "Avec autant de sessions, vous pouvez seulement toutes les poursuivre ou n’en poursuivre aucune.",
    ),
    ("fr", "ask.resumeAll", "Tout poursuivre"),
    ("fr", "ask.dismiss", "Ne pas poursuivre"),
    ("fr", "progress.running", "Poursuite des sessions {done}/{total}"),
    ("fr", "progress.done.one", "{count} session poursuivie"),
    ("fr", "progress.done.other", "{count} sessions poursuivies"),
    ("fr", "progress.partial", "Sessions poursuivies : {resumed} sur {total}, {failed} en échec"),
    ("fr", "progress.close", "Fermer"),
    ("fr", "earlier.title", "Redémarrage du {time}"),
    ("fr", "status.queued", "En attente"),
    ("fr", "status.resuming", "Poursuite en cours"),
    ("fr", "status.resumed", "Poursuivie"),
    ("fr", "status.failed", "Échec"),
    ("fr", "failure.session/agent-busy", "La session est occupée. Essayez de la poursuivre plus tard."),
    ("fr", "failure.session/writer-held", "Une autre instance de l’application utilise cette session."),
    ("fr", "failure.SESSION_AUTO_RESUME_UNFLUSHED", "Le message de poursuite n’a peut-être pas été enregistré."),
    ("fr", "failure.other", "Poursuite impossible : {message}"),
    ("fr", "session.untitled", "Session sans titre"),
    ("fr", "session.open", "Ouvrir la session : {title}"),
    ("de", "panel.label", "Sitzungswiederherstellung"),
    ("de", "ask.heading.one", "{count} Sitzung wurde durch einen Neustart unterbrochen"),
    ("de", "ask.heading.other", "{count} Sitzungen wurden durch einen Neustart unterbrochen"),
    ("de", "ask.hint.settled", "In jeder fortgesetzten Sitzung wird das Modell über den Neustart informiert."),
    (
        "de",
        "ask.hint.unsettled",
        "Die App wurde kurz nach dem letzten Start beendet, daher wurden Sitzungen nicht automatisch fortgesetzt. Wählen Sie aus, welche fortgesetzt werden sollen.",
    ),
    ("de", "ask.resume", "Auswahl fortsetzen ({count})"),
    ("de", "ask.selectAll", "Alle auswählen"),
    ("de", "ask.bulkHint", "Bei so vielen Sitzungen können Sie nur alle oder keine fortsetzen."),
    ("de", "ask.resumeAll", "Alle fortsetzen"),
    ("de", "ask.dismiss", "Nicht fortsetzen"),
    ("de", "progress.running", "Sitzungen werden fortgesetzt {done}/{total}"),
    ("de", "progress.done.one", "{count} Sitzung fortgesetzt"),
    ("de", "progress.done.other", "{count} Sitzungen fortgesetzt"),
    ("de", "progress.partial", "{resumed} von {total} Sitzungen fortgesetzt, {failed} fehlgeschlagen"),
    ("de", "progress.close", "Schließen"),
    ("de", "earlier.title", "Neustart am {time}"),
    ("de", "status.queued", "Wartet"),
    ("de", "status.resuming", "Wird fortgesetzt"),
    ("de", "status.resumed", "Fortgesetzt"),
    ("de", "status.failed", "Fehlgeschlagen"),
    ("de", "failure.session/agent-busy", "Die Sitzung ist gerade aktiv. Versuchen Sie später, sie fortzusetzen."),
    ("de", "failure.session/writer-held", "Eine andere Instanz der App verwendet diese Sitzung."),
    (
        "de",
        "failure.SESSION_AUTO_RESUME_UNFLUSHED",
        "Die Fortsetzungsnachricht wurde möglicherweise nicht gespeichert.",
    ),
    ("de", "failure.other", "Fortsetzen nicht möglich: {message}"),
    ("de", "session.untitled", "Unbenannte Sitzung"),
    ("de", "session.open", "Sitzung öffnen: {title}"),
    ("ru", "panel.label", "Восстановление сеансов"),
    ("ru", "ask.heading.one", "Сеансов, прерванных перезапуском: {count}"),
    ("ru", "ask.heading.other", "Сеансов, прерванных перезапуском: {count}"),
    ("ru", "ask.hint.settled", "В каждом продолженном сеансе модели сообщается о перезапуске."),
    (
        "ru",
        "ask.hint.unsettled",
        "Приложение завершило работу вскоре после последнего запуска, поэтому сеансы не были продолжены автоматически. Выберите, какие продолжить.",
    ),
    ("ru", "ask.resume", "Продолжить выбранные ({count})"),
    ("ru", "ask.selectAll", "Выбрать все"),
    ("ru", "ask.bulkHint", "Сеансов слишком много: можно продолжить только все или ни одного."),
    ("ru", "ask.resumeAll", "Продолжить все"),
    ("ru", "ask.dismiss", "Не продолжать"),
    ("ru", "progress.running", "Продолжение сеансов {done}/{total}"),
    ("ru", "progress.done.one", "Продолжено сеансов: {count}"),
    ("ru", "progress.done.other", "Продолжено сеансов: {count}"),
    ("ru", "progress.partial", "Продолжено сеансов: {resumed} из {total}, с ошибкой: {failed}"),
    ("ru", "progress.close", "Закрыть"),
    ("ru", "earlier.title", "Перезапуск {time}"),
    ("ru", "status.queued", "Ожидание"),
    ("ru", "status.resuming", "Продолжается"),
    ("ru", "status.resumed", "Продолжен"),
    ("ru", "status.failed", "Ошибка"),
    ("ru", "failure.session/agent-busy", "Сеанс занят. Попробуйте продолжить его позже."),
    ("ru", "failure.session/writer-held", "Этот сеанс использует другой экземпляр приложения."),
    ("ru", "failure.SESSION_AUTO_RESUME_UNFLUSHED", "Сообщение о продолжении, возможно, не сохранено."),
    ("ru", "failure.other", "Не удалось продолжить: {message}"),
    ("ru", "session.untitled", "Сеанс без названия"),
    ("ru", "session.open", "Открыть сеанс: {title}"),
    ("pt", "panel.label", "Recuperação de sessões"),
    ("pt", "ask.heading.one", "{count} sessão foi interrompida por um reinício"),
    ("pt", "ask.heading.other", "{count} sessões foram interrompidas por um reinício"),
    ("pt", "ask.hint.settled", "Em cada sessão continuada, o modelo é informado sobre o reinício."),
    (
        "pt",
        "ask.hint.unsettled",
        "O aplicativo fechou logo após a última inicialização, então as sessões não foram continuadas automaticamente. Escolha quais continuar.",
    ),
    ("pt", "ask.resume", "Continuar selecionadas ({count})"),
    ("pt", "ask.selectAll", "Selecionar todas"),
    ("pt", "ask.bulkHint", "Com tantas sessões, só é possível continuar todas ou nenhuma."),
    ("pt", "ask.resumeAll", "Continuar todas"),
    ("pt", "ask.dismiss", "Não continuar"),
    ("pt", "progress.running", "Continuando sessões {done}/{total}"),
    ("pt", "progress.done.one", "{count} sessão continuada"),
    ("pt", "progress.done.other", "{count} sessões continuadas"),
    ("pt", "progress.partial", "{resumed} de {total} sessões continuadas, {failed} com falha"),
    ("pt", "progress.close", "Fechar"),
    ("pt", "earlier.title", "Reinício em {time}"),
    ("pt", "status.queued", "Aguardando"),
    ("pt", "status.resuming", "Continuando"),
    ("pt", "status.resumed", "Continuada"),
    ("pt", "status.failed", "Falhou"),
    ("pt", "failure.session/agent-busy", "A sessão está ocupada. Tente continuá-la mais tarde."),
    ("pt", "failure.session/writer-held", "Outra instância do aplicativo está usando esta sessão."),
    ("pt", "failure.SESSION_AUTO_RESUME_UNFLUSHED", "A mensagem de continuação pode não ter sido salva."),
    ("pt", "failure.other", "Não foi possível continuar: {message}"),
    ("pt", "session.untitled", "Sessão sem título"),
    ("pt", "session.open", "Abrir sessão: {title}"),
];

/// Translate one key in `language` (primary subtag), falling back to English, then substitute `{name}` arguments.
pub(super) fn copy(language: &str, key: &str, args: &[(&str, &str)]) -> String {
    let primary = language.split(['-', '_']).next().unwrap_or(language);
    let find = |lang: &str| COPY.iter().find(|(l, k, _)| *l == lang && *k == key).map(|(_, _, v)| *v);
    let mut text = find(primary).or_else(|| find("en")).unwrap_or(key).to_owned();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// Oracle `REASONS`: failure codes with their own localized reason.
const REASONS: &[&str] = &["session/agent-busy", "session/writer-held", "SESSION_AUTO_RESUME_UNFLUSHED"];

/// Oracle `label`: the title, or the untitled placeholder.
pub(super) fn label(item: &Item, language: &str) -> String {
    item.title.clone().unwrap_or_else(|| copy(language, "session.untitled", &[]))
}

/// Oracle `reasonText`: the localized reason of a failure or an unsaved continuation message.
pub(super) fn reason(item: &Item, language: &str) -> Option<String> {
    if let Some(code) = item.error_code.as_deref().filter(|code| REASONS.contains(code)) {
        return Some(copy(language, &format!("failure.{code}"), &[]));
    }
    (item.status == Status::Failed)
        .then(|| copy(language, "failure.other", &[("message", item.error.as_deref().unwrap_or_default())]))
}

/// Oracle `summary`: the running count, or the settled summary of a progress list.
pub(super) fn summary(items: &[Item], language: &str) -> String {
    let resumed = items.iter().filter(|item| item.status == Status::Resumed).count();
    let failed = items.iter().filter(|item| item.status == Status::Failed).count();
    let total = items.len().to_string();
    if resumed + failed < items.len() {
        return copy(language, "progress.running", &[("done", &(resumed + failed).to_string()), ("total", &total)]);
    }
    if failed > 0 {
        return copy(
            language,
            "progress.partial",
            &[("resumed", &resumed.to_string()), ("failed", &failed.to_string()), ("total", &total)],
        );
    }
    let key = if resumed == 1 { "progress.done.one" } else { "progress.done.other" };
    copy(language, key, &[("count", &resumed.to_string())])
}

/// Whether a stream failure means the Host does not serve the view to this peer at all: the
/// bundle is off, so no method exports the endpoint or it refuses, or the peer lacks owner access.
pub(super) fn unavailable(error: &str) -> bool {
    ["no active Remote method exports this endpoint", "bundle is not enabled", "requires owner access"]
        .iter()
        .any(|reason| error.contains(reason))
}

/// Oracle `RETRY_BASE_MS` and `RETRY_MAX_MS`: reopening a failed view stream backs off.
const RETRY_BASE_MS: u64 = 1_000;
const RETRY_MAX_MS: u64 = 30_000;

fn dot(status: Status) -> StateDotState {
    match status {
        Status::AwaitingDecision | Status::Queued => StateDotState::Idle,
        Status::Resuming => StateDotState::Ongoing,
        Status::Resumed => StateDotState::Done,
        Status::Failed => StateDotState::Error,
    }
}

fn status_key(status: Status) -> &'static str {
    match status {
        Status::AwaitingDecision => "status.awaiting-decision",
        Status::Queued => "status.queued",
        Status::Resuming => "status.resuming",
        Status::Resumed => "status.resumed",
        Status::Failed => "status.failed",
    }
}

fn medium_month(language: &str, month: usize) -> &'static str {
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const ES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"];
    const FR: [&str; 12] =
        ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    const RU: [&str; 12] =
        ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."];
    const PT: [&str; 12] =
        ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];
    let table = match language {
        "es" => &ES,
        "fr" => &FR,
        "ru" => &RU,
        "pt" => &PT,
        _ => &EN,
    };
    table[month.min(11)]
}

/// `Intl.DateTimeFormat(language, { dateStyle: 'medium', timeStyle: 'short' })` in local time.
pub(super) fn restart_time(ms: f64, language: &str) -> String {
    use chrono::{Datelike, Timelike};
    let Some(time) = chrono::DateTime::from_timestamp_millis(ms as i64).map(|t| t.with_timezone(&chrono::Local)) else {
        return String::new();
    };
    let language = language.split(['-', '_']).next().unwrap_or(language);
    let (year, month, day) = (time.year(), time.month0() as usize, time.day());
    let clock = format!("{:02}:{:02}", time.hour(), time.minute());
    match language {
        "zh" => format!("{year}年{}月{day}日 {clock}", month + 1),
        "ja" => format!("{year}/{}/{day} {clock}", month + 1),
        "de" => format!("{day:02}.{:02}.{year}, {clock}", month + 1),
        "es" | "fr" => format!("{day} {} {year}, {clock}", medium_month(language, month)),
        "ru" => format!("{day} {} {year} г., {clock}", medium_month(language, month)),
        "pt" => format!("{day} de {} de {year}, {clock}", medium_month(language, month)),
        _ => {
            let (hour, half) = match time.hour() {
                0 => (12, "AM"),
                h @ 1..=11 => (h, "AM"),
                12 => (12, "PM"),
                h => (h - 12, "PM"),
            };
            format!("{} {day}, {year}, {hour}:{:02}\u{202f}{half}", medium_month("en", month), time.minute())
        }
    }
}

/// The recovery card in `shell.overlay` (oracle `RecoveryCard` with `mount.ts`'s `follow`).
pub(super) struct RecoveryCard {
    hero: WeakEntity<Hero>,
    view: Option<View>,
    /// The view a decision was sent from: controls stay disabled until a newer view arrives.
    sent_from: Option<View>,
    /// Sessions the user unchecked in the ask list.
    excluded: HashSet<String>,
    failures: u32,
    _mux: Option<Mux>,
}

impl RecoveryCard {
    pub(super) fn new(hero: WeakEntity<Hero>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut card = Self { hero, view: None, sent_from: None, excluded: HashSet::new(), failures: 0, _mux: None };
        card.open(window, cx);
        card
    }

    /// Open the view stream; a terminal failure hides the card and reopens after a backoff.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let error_owner = owner.clone();
        let item_window = window.to_async(cx);
        let error_window = window.to_async(cx);
        let mux = Mux::open(
            &[("sessionAutoResume/watch", json!({}))],
            move |_, value| {
                let _ = item_window.clone().update(|_, cx| {
                    let _ = owner.update(cx, |this, cx| match serde_json::from_value::<View>(value) {
                        Ok(view) => {
                            this.failures = 0;
                            this.accept(view);
                            cx.notify();
                        }
                        Err(error) => {
                            log::warn!("sessionAutoResume/watch sent a view this client cannot read: {error}")
                        }
                    });
                });
            },
            move |error| {
                let _ = error_window.clone().update(|window, cx| {
                    let _ = error_owner.update(cx, |this, cx| {
                        if unavailable(&error) {
                            // rc.3 follows the view only while Remote access allows it: a Host
                            // without the bundle, or a peer that is not the owner, has no card.
                            log::debug!("session-auto-resume: view stream unavailable: {error}");
                            this.withdraw(cx);
                        } else {
                            log::debug!("session-auto-resume: view stream stopped; reopening it: {error}");
                            this.reopen_later(window, cx);
                        }
                    });
                });
            },
        );
        match mux {
            Ok(mux) => self._mux = Some(mux),
            Err(error) => {
                log::debug!("session-auto-resume: view stream could not open: {error}");
                self.reopen_later(window, cx);
            }
        }
    }

    /// Hide the card and stop following the view.
    fn withdraw(&mut self, cx: &mut Context<Self>) {
        self._mux = None;
        self.view = None;
        self.sent_from = None;
        cx.notify();
    }

    fn reopen_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.withdraw(cx);
        let delay = RETRY_MAX_MS.min(RETRY_BASE_MS.saturating_mul(1u64 << self.failures.min(16)));
        self.failures += 1;
        let owner = cx.weak_entity();
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(Duration::from_millis(delay)).await;
            let _ = cx.update(|window, cx| {
                let _ = owner.update(cx, |this, cx| this.open(window, cx));
            });
        })
        .detach();
    }

    fn accept(&mut self, view: View) {
        let awaiting = view
            .items
            .iter()
            .filter(|item| item.status == Status::AwaitingDecision)
            .map(|item| item.session_id.clone())
            .collect::<HashSet<_>>();
        self.excluded.retain(|id| awaiting.contains(id));
        self.view = Some(view);
    }

    fn pending(&self) -> bool {
        self.sent_from.is_some() && self.sent_from == self.view
    }

    /// Send one decision; the view stream publishes its effect.
    fn send(&mut self, decision: Decision, cx: &mut Context<Self>) {
        self.sent_from = self.view.clone();
        cx.notify();
        let owner = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = crate::transport::unary::<serde_json::Value>(
                "sessionAutoResume/decide",
                json!({ "decision": decision }),
            )
            .await;
            if let Err(error) = result {
                log::warn!("session-auto-resume: decision failed; the card enables its controls again: {error}");
                let _ = owner.update(cx, |this, cx| {
                    this.sent_from = None;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn open_session(&self, session: &str, window: &mut Window, cx: &mut App) {
        let session = session.to_owned();
        let _ = self.hero.update(cx, |hero, cx| hero.open_session(Some(&session), window, cx));
    }

    fn rows(&self, items: &[Item], prefix: &str, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let reduced = super::motion::reduced();
        div()
            .id(SharedString::from(format!("session-auto-resume-{prefix}-list")))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .max_h(px(if prefix == "current" { 232.0 } else { 120.0 }))
            .pr(px(4.0))
            .overflow_y_scroll()
            .children(items.iter().map(|item| {
                let name = label(item, language);
                let reason = reason(item, language);
                let session = item.session_id.clone();
                let owner = cx.weak_entity();
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_h(px(24.0))
                            .child(div().flex_none().child(state_dot(
                                dot(item.status),
                                None,
                                StateDotAppearance::Dot,
                                reduced,
                                SharedString::from(format!("session-auto-resume-dot-{prefix}-{}", item.session_id)),
                                cx,
                            )))
                            .child(
                                div()
                                    .id(SharedString::from(format!(
                                        "session-auto-resume-open-{prefix}-{}",
                                        item.session_id
                                    )))
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .cursor_pointer()
                                    .hover(move |style| style.text_color(p.alias_brand_primary).underline())
                                    .child(name)
                                    .on_click(move |_, window, cx| {
                                        let _ = owner.update(cx, |this, cx| this.open_session(&session, window, cx));
                                    }),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(if item.status == Status::Failed {
                                        p.alias_state_error_primary
                                    } else {
                                        p.alias_label_secondary
                                    })
                                    .child(copy(language, status_key(item.status), &[])),
                            ),
                    )
                    .when_some(reason, |row, reason| {
                        row.child(div().ml(px(18.0)).text_color(p.alias_label_secondary).child(reason))
                    })
            }))
            .into_any_element()
    }

    fn ask_section(&self, view: &View, awaiting: &[Item], language: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let pending = self.pending();
        let bulk = awaiting.len() > view.selection_limit;
        let ids = awaiting.iter().map(|item| item.session_id.clone()).collect::<Vec<_>>();
        let selected = ids.iter().filter(|id| !self.excluded.contains(*id)).cloned().collect::<Vec<_>>();
        let heading_key = if awaiting.len() == 1 { "ask.heading.one" } else { "ask.heading.other" };
        let hint_key =
            if view.previous_run == PreviousRun::Settled { "ask.hint.settled" } else { "ask.hint.unsettled" };
        let owner = cx.weak_entity();
        let action = |decision: Decision| -> Rc<dyn Fn(&mut Window, &mut App)> {
            let owner = owner.clone();
            Rc::new(move |_, cx| {
                let decision = decision.clone();
                let _ = owner.update(cx, |this, cx| this.send(decision, cx));
            })
        };
        let dismiss = action(Decision { resume: vec![], dismiss: ids.clone(), acknowledge: vec![] });
        let resume_all = action(Decision { resume: ids.clone(), dismiss: vec![], acknowledge: vec![] });
        let resume_selected = action(Decision {
            resume: selected.clone(),
            dismiss: ids.iter().filter(|id| self.excluded.contains(*id)).cloned().collect(),
            acknowledge: vec![],
        });
        let all = selected.len() == ids.len();
        let toggle_all = {
            let owner = owner.clone();
            let ids = ids.clone();
            Rc::new(move |checked: bool, _: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |this, cx| {
                    this.excluded = if checked { HashSet::new() } else { ids.iter().cloned().collect() };
                    cx.notify();
                });
            }) as Rc<dyn Fn(bool, &mut Window, &mut App)>
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(heading(copy(language, heading_key, &[("count", &awaiting.len().to_string())])))
            .child(div().text_color(p.alias_label_secondary).child(copy(language, hint_key, &[])))
            .when(bulk, |section| {
                section.child(div().text_color(p.alias_label_secondary).child(copy(language, "ask.bulkHint", &[])))
            })
            .when(!bulk && awaiting.len() > 1, |section| {
                section.child(
                    checkbox_mixed(
                        "session-auto-resume-select-all",
                        all,
                        !selected.is_empty() && !all,
                        copy(language, "ask.selectAll", &[]),
                        false,
                        false,
                        toggle_all,
                        cx,
                    )
                    .text_size(px(13.0)),
                )
            })
            .when(!bulk, |section| {
                section.child(
                    div()
                        .id("session-auto-resume-ask-list")
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .max_h(px(232.0))
                        .pr(px(4.0))
                        .overflow_y_scroll()
                        .children(awaiting.iter().map(|item| {
                            let session = item.session_id.clone();
                            let owner = owner.clone();
                            let toggle = Rc::new(move |checked: bool, _: &mut Window, cx: &mut App| {
                                let session = session.clone();
                                let _ = owner.update(cx, |this, cx| {
                                    if checked {
                                        this.excluded.remove(&session);
                                    } else {
                                        this.excluded.insert(session);
                                    }
                                    cx.notify();
                                });
                            });
                            div().flex_none().flex().items_center().gap(px(8.0)).min_h(px(24.0)).child(
                                checkbox_mixed(
                                    SharedString::from(format!("session-auto-resume-check-{}", item.session_id)),
                                    !self.excluded.contains(&item.session_id),
                                    false,
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(label(item, language)),
                                    false,
                                    false,
                                    toggle,
                                    cx,
                                )
                                .min_w_0()
                                .text_size(px(13.0)),
                            )
                        })),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.0))
                    .child(button(
                        "session-auto-resume-dismiss",
                        copy(language, "ask.dismiss", &[]),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        None,
                        pending,
                        Some(dismiss),
                        cx,
                    ))
                    .when(bulk, |actions| {
                        actions.child(button(
                            "session-auto-resume-resume-all",
                            copy(language, "ask.resumeAll", &[]),
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            None,
                            pending,
                            Some(resume_all.clone()),
                            cx,
                        ))
                    })
                    .when(!bulk, |actions| {
                        actions.child(button(
                            "session-auto-resume-resume",
                            copy(language, "ask.resume", &[("count", &selected.len().to_string())]),
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            None,
                            pending || selected.is_empty(),
                            Some(resume_selected.clone()),
                            cx,
                        ))
                    }),
            )
            .into_any_element()
    }

    fn progress_section(&self, progress: &[Item], language: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let done = progress.iter().filter(|item| matches!(item.status, Status::Resumed | Status::Failed)).count();
        let owner = cx.weak_entity();
        let ids = progress.iter().map(|item| item.session_id.clone()).collect::<Vec<_>>();
        let close: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
            let decision = Decision { resume: vec![], dismiss: ids.clone(), acknowledge: vec![] };
            let _ = owner.update(cx, |this, cx| this.send(decision, cx));
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(heading(summary(progress, language)))
                    .when(done == progress.len(), |header| {
                        header.child(button(
                            "session-auto-resume-progress-close",
                            copy(language, "progress.close", &[]),
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            None,
                            self.pending(),
                            Some(close),
                            cx,
                        ))
                    }),
            )
            .when(done < progress.len(), |section| {
                section.child(
                    div().h(px(4.0)).overflow_hidden().rounded(px(radius::XS)).bg(p.alias_border_l1).child(
                        div()
                            .h_full()
                            .w(gpui::relative(done as f32 / progress.len() as f32))
                            .rounded(px(radius::XS))
                            .bg(p.alias_brand_primary),
                    ),
                )
            })
            .child(self.rows(progress, "current", language, cx))
            .into_any_element()
    }

    fn earlier_run(&self, run: &EarlierRun, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let run_id = run.run_id.clone();
        let close: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
            let decision = Decision { resume: vec![], dismiss: vec![], acknowledge: vec![run_id.clone()] };
            let _ = owner.update(cx, |this, cx| this.send(decision, cx));
        });
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(heading(copy(
                        language,
                        "earlier.title",
                        &[("time", &restart_time(run.started_at, language))],
                    )))
                    .child(button(
                        SharedString::from(format!("session-auto-resume-close-{}", run.run_id)),
                        copy(language, "progress.close", &[]),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        None,
                        self.pending(),
                        Some(close),
                        cx,
                    )),
            )
            .child(div().text_color(p.alias_label_secondary).child(summary(&run.items, language)))
            .child(self.rows(&run.items, &run.run_id, language, cx))
            .into_any_element()
    }
}

fn heading(text: String) -> impl IntoElement {
    div().text_size(px(14.0)).line_height(px(22.0)).font_weight(gpui::FontWeight::MEDIUM).child(text)
}

/// Oracle `.section + .section` and `.run + .run`: a hairline and 16px above every later block.
fn separated(index: usize, block: AnyElement, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    if index == 0 {
        return block;
    }
    div()
        .flex_none()
        .pt(px(16.0))
        .border_t(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l1)
        .child(block)
        .into_any_element()
}

impl Render for RecoveryCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.view.clone().filter(|view| !view.items.is_empty() || !view.earlier_runs.is_empty())
        else {
            return div().into_any_element();
        };
        let language = cx.global::<Catalog>().locale().code().to_owned();
        let p = cx.theme().palette;
        let awaiting =
            view.items.iter().filter(|item| item.status == Status::AwaitingDecision).cloned().collect::<Vec<_>>();
        let progress =
            view.items.iter().filter(|item| item.status != Status::AwaitingDecision).cloned().collect::<Vec<_>>();
        let mut sections = Vec::new();
        if !awaiting.is_empty() {
            sections.push(self.ask_section(&view, &awaiting, &language, cx));
        }
        if !progress.is_empty() {
            sections.push(self.progress_section(&progress, &language, cx));
        }
        if !view.earlier_runs.is_empty() {
            let runs = view
                .earlier_runs
                .iter()
                .enumerate()
                .map(|(index, run)| {
                    let block = self.earlier_run(run, &language, cx);
                    separated(index, block, cx)
                })
                .collect::<Vec<_>>();
            sections.push(
                div()
                    .id("session-auto-resume-earlier")
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(runs)
                    .into_any_element(),
            );
        }
        let sections =
            sections.into_iter().enumerate().map(|(index, block)| separated(index, block, cx)).collect::<Vec<_>>();
        let chrome = if crate::platform::darwin_frame() && !window.is_fullscreen() {
            super::shell::FRAME_TOP_CLEARANCE
        } else {
            0.0
        };
        let bounds = window.viewport_size();
        let narrow = f32::from(bounds.width) <= 480.0;
        div()
            .id("session-auto-resume-card")
            .absolute()
            .top(px(chrome + 84.0))
            .map(|card| if narrow { card.left(px(12.0)).right(px(12.0)) } else { card.right(px(16.0)) })
            .when(!narrow, |card| card.w(px(320.0f32.min(f32::from(bounds.width) - 32.0))))
            .max_h(px((f32::from(bounds.height) - chrome - 100.0).max(120.0)))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .overflow_hidden()
            .p(px(16.0))
            .rounded(px(radius::LG))
            .bg(p.alias_bg_layer_2)
            .text_color(p.alias_label_primary)
            .shadow(dsh_client_ui_primitives::units::u129a::shadow_lv3())
            .text_size(px(13.0))
            .line_height(px(20.0))
            .occlude()
            .children(sections)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, status: Status) -> Item {
        Item { session_id: id.into(), title: None, status, error: None, error_code: None }
    }

    #[test]
    fn every_language_has_every_english_key() {
        let english = COPY.iter().filter(|(l, _, _)| *l == "en").map(|(_, k, _)| *k).collect::<Vec<_>>();
        assert_eq!(english.len(), 26);
        for lang in ["zh", "ja", "es", "fr", "de", "ru", "pt"] {
            for key in &english {
                assert!(COPY.iter().any(|(l, k, _)| *l == lang && k == key), "{lang} {key}");
            }
        }
    }

    #[test]
    fn view_frames_parse_from_the_wire() {
        let view: View = serde_json::from_value(serde_json::json!({
            "previousRun": "unsettled",
            "selectionLimit": 10,
            "items": [{"sessionId": "s1", "title": "Fix the build", "status": "awaiting-decision"}],
            "earlierRuns": [{"runId": "r1", "startedAt": 1.0, "items": [
                {"sessionId": "s2", "status": "failed", "error": "boom", "errorCode": "session/writer-held"}
            ]}]
        }))
        .unwrap();
        assert_eq!(view.items[0].status, Status::AwaitingDecision);
        assert_eq!(
            reason(&view.earlier_runs[0].items[0], "en").unwrap(),
            "Another instance of the app is using this session."
        );
        let decision = serde_json::to_value(Decision { resume: vec!["s1".into()], ..Decision::default() }).unwrap();
        assert_eq!(decision, serde_json::json!({"resume": ["s1"], "dismiss": []}));
    }

    #[test]
    fn restart_times_follow_the_medium_date_and_short_time_of_each_language() {
        // Noon UTC on 17 December keeps the local date on the 17th in every time zone but the extremes.
        let ms = 1_797_508_800_000.0;
        let en = restart_time(ms, "en");
        assert!(
            en.starts_with("Dec 1") && en.contains(", 2026, ") && (en.ends_with("AM") || en.ends_with("PM")),
            "{en}"
        );
        assert!(restart_time(ms, "zh-CN").starts_with("2026年12月1"));
        assert!(restart_time(ms, "de").contains(".12.2026, "));
        assert!(restart_time(ms, "fr").contains(" déc. 2026, "));
        assert!(restart_time(ms, "ru").contains(" дек. 2026 г., "));
        assert!(restart_time(ms, "pt").contains(" de dez. de 2026, "));
    }

    #[test]
    fn only_a_missing_method_or_denied_access_stops_the_view_stream() {
        assert!(unavailable(
            "sessionAutoResume/watch: typert gateway: sessionAutoResume/watch: no active Remote method exports this endpoint"
        ));
        assert!(unavailable("sessionAutoResume/watch: Session auto-resume requires owner access"));
        assert!(unavailable("speech/follow: gateway/endpoint-unavailable: the voice-input bundle is not enabled"));
        assert!(!unavailable("Host event connection closed (1006)"));
    }

    #[test]
    fn summaries_count_running_partial_and_done() {
        let running = [item("a", Status::Resumed), item("b", Status::Resuming)];
        assert_eq!(summary(&running, "en"), "Continuing sessions 1/2");
        let partial = [item("a", Status::Resumed), item("b", Status::Failed)];
        assert_eq!(summary(&partial, "en"), "1 of 2 sessions continued, 1 failed");
        assert_eq!(summary(&[item("a", Status::Resumed)], "en"), "Continued 1 session");
        let failed = Item { error: Some("gone".into()), ..item("c", Status::Failed) };
        assert_eq!(reason(&failed, "en").unwrap(), "Could not continue: gone");
        assert_eq!(reason(&item("d", Status::Resumed), "en"), None);
    }
}
