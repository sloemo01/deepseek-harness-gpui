//! Read aloud (0.3.0-rc.3 `dsh-client-ui-read-aloud`): the speaker control in a reply's action row, the reading
//! notice over the composer, and the voice preference in the bundle details. One status mirror of
//! `readAloud/follow` and one [`Reader`] serve every control.

mod player;
mod reader;

use std::rc::Rc;
use std::time::Duration;

use base64::Engine as _;
use dsh_client_ui_primitives::units::u133a::menu::{Menu, MenuEntry, MenuItem};
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::icons::icon;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog};
use futures::StreamExt as _;
use futures::future::LocalBoxFuture;
use futures::stream::LocalBoxStream;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, BackgroundExecutor, Context, Entity,
    ForegroundExecutor, Global, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::transport::{Mux, UnaryFailure};

pub(super) use reader::Phase;
use reader::{Failure, Plan, Player, Ports, Reader, ReaderState, Target};

use super::Hero;

/// The bundle whose details hold the voice preference.
pub(super) const BUNDLE: &str = "@deepseek-ai/dsh-read-aloud-bundle";

/// rc.3 `client/locales.ts`, all eight dictionaries verbatim.
const COPY: &[(&str, &str, &str)] = &[
    ("zh", "read", "朗读"),
    ("zh", "stop", "停止朗读"),
    ("zh", "notice.no-text", "这条回复没有可朗读的文字"),
    ("zh", "notice.failed", "朗读中断，再次点击朗读按钮可继续"),
    ("zh", "notice.rate-limited", "语音合成请求过于频繁，稍后再次点击朗读按钮可继续"),
    ("zh", "notice.service-unavailable", "语音合成服务暂时不可用，稍后再次点击朗读按钮可继续"),
    ("zh", "notice.timeout", "语音合成超时，再次点击朗读按钮可继续"),
    ("zh", "notice.service-error", "语音合成出错，再次点击朗读按钮可继续"),
    ("zh", "notice.sign-in-required", "朗读需要登录 DeepSeek 账号或配置 API Key"),
    ("zh", "notice.api-key-invalid", "DeepSeek API Key 无效，请在模型设置中更换"),
    ("zh", "notice.quota-exceeded", "DeepSeek 账户余额不足，无法继续朗读"),
    ("zh", "notice.text-rejected", "这段内容无法朗读"),
    ("zh", "settings.signInRequired", "登录 DeepSeek 账号或配置 API Key 后，回复下方会显示朗读按钮"),
    ("zh", "settings.signIn", "登录 DeepSeek"),
    ("zh", "settings.unavailable", "语音合成服务尚未就绪，暂时无法朗读"),
    (
        "zh",
        "settings.billing",
        "朗读使用 DeepSeek 云端语音合成，按提交合成的字符计费，由 DeepSeek 账号或 API Key 支付。回复按段提交，停止朗读后不再提交后面的段落。",
    ),
    (
        "zh",
        "settings.languages",
        "朗读支持普通话、粤语、英语、日语、韩语、马来语、阿拉伯语、印尼语、泰语和越南语，按回复的文字自动识别语种。",
    ),
    ("zh", "settings.guide", "语音合成指南"),
    ("zh", "settings.guideUrl", "https://api-docs.deepseek.com/zh-cn/guides/tts"),
    ("zh", "settings.voice", "音色"),
    ("zh", "settings.sample", "试听"),
    ("zh", "settings.sampleStop", "停止试听"),
    ("zh", "settings.sampleLanguage", "zh"),
    ("zh", "settings.voiceFailed", "音色没有保存，请稍后再试"),
    ("zh", "voice.stella", "海星（女声）"),
    ("zh", "voice.tide", "暗潮（男声）"),
    ("zh", "sample.unavailable", "试听失败，语音合成服务暂时不可用"),
    ("zh", "sample.credential", "试听失败，请检查 DeepSeek 账号登录、API Key 或账户余额"),
    ("en", "read", "Read aloud"),
    ("en", "stop", "Stop reading"),
    ("en", "notice.no-text", "This reply has no text to read aloud"),
    ("en", "notice.failed", "Reading was interrupted. Select Read aloud again to continue"),
    (
        "en",
        "notice.rate-limited",
        "Too many speech synthesis requests. Select Read aloud again in a moment to continue",
    ),
    (
        "en",
        "notice.service-unavailable",
        "Speech synthesis is unavailable right now. Select Read aloud again in a moment to continue",
    ),
    ("en", "notice.timeout", "Speech synthesis timed out. Select Read aloud again to continue"),
    ("en", "notice.service-error", "Speech synthesis failed. Select Read aloud again to continue"),
    ("en", "notice.sign-in-required", "Reading aloud requires a DeepSeek account sign-in or an API key"),
    ("en", "notice.api-key-invalid", "The DeepSeek API key is invalid. Replace it in model settings"),
    ("en", "notice.quota-exceeded", "Your DeepSeek balance is too low to continue reading"),
    ("en", "notice.text-rejected", "This content cannot be read aloud"),
    (
        "en",
        "settings.signInRequired",
        "Sign in to DeepSeek or configure an API key to show the Read aloud button under replies",
    ),
    ("en", "settings.signIn", "Sign in to DeepSeek"),
    ("en", "settings.unavailable", "Speech synthesis is not ready, so replies cannot be read aloud yet"),
    (
        "en",
        "settings.billing",
        "Reading aloud uses DeepSeek cloud speech synthesis, billed per submitted character to your DeepSeek account or API key. A reply is submitted one segment at a time, and stopping a reading submits no further segments.",
    ),
    (
        "en",
        "settings.languages",
        "Reading supports Mandarin, Cantonese, English, Japanese, Korean, Malay, Arabic, Indonesian, Thai, and Vietnamese. The language is detected from the text of the reply.",
    ),
    ("en", "settings.guide", "Speech synthesis guide"),
    ("en", "settings.guideUrl", "https://api-docs.deepseek.com/guides/tts"),
    ("en", "settings.voice", "Voice"),
    ("en", "settings.sample", "Listen"),
    ("en", "settings.sampleStop", "Stop"),
    ("en", "settings.sampleLanguage", "en"),
    ("en", "settings.voiceFailed", "The voice was not saved. Try again in a moment"),
    ("en", "voice.stella", "Stella (female)"),
    ("en", "voice.tide", "Tide (male)"),
    ("en", "sample.unavailable", "The sample could not be played. Speech synthesis is unavailable right now"),
    ("en", "sample.credential", "The sample could not be played. Check your DeepSeek sign-in, API key, or balance"),
    ("ja", "read", "読み上げ"),
    ("ja", "stop", "読み上げを停止"),
    ("ja", "notice.no-text", "この返信には読み上げできるテキストがありません"),
    ("ja", "notice.failed", "読み上げが中断されました。もう一度読み上げボタンを押すと続きから再開します"),
    (
        "ja",
        "notice.rate-limited",
        "音声合成のリクエストが多すぎます。しばらくしてからもう一度読み上げボタンを押すと続きから再開します",
    ),
    (
        "ja",
        "notice.service-unavailable",
        "音声合成サービスは現在利用できません。しばらくしてからもう一度読み上げボタンを押すと続きから再開します",
    ),
    ("ja", "notice.timeout", "音声合成がタイムアウトしました。もう一度読み上げボタンを押すと続きから再開します"),
    ("ja", "notice.service-error", "音声合成でエラーが発生しました。もう一度読み上げボタンを押すと続きから再開します"),
    ("ja", "notice.sign-in-required", "読み上げには DeepSeek アカウントへのサインインまたは API Key が必要です"),
    ("ja", "notice.api-key-invalid", "DeepSeek API Key が無効です。モデル設定で変更してください"),
    ("ja", "notice.quota-exceeded", "DeepSeek アカウントの残高が不足しているため、読み上げを続けられません"),
    ("ja", "notice.text-rejected", "この内容は読み上げできません"),
    (
        "ja",
        "settings.signInRequired",
        "DeepSeek にサインインするか API Key を設定すると、返信の下に読み上げボタンが表示されます",
    ),
    ("ja", "settings.signIn", "DeepSeek にサインイン"),
    ("ja", "settings.unavailable", "音声合成サービスの準備ができていないため、まだ読み上げできません"),
    (
        "ja",
        "settings.billing",
        "読み上げは DeepSeek のクラウド音声合成を使用し、送信した文字数に応じて DeepSeek アカウントまたは API Key に課金されます。返信は区間ごとに送信され、読み上げを停止すると以降の区間は送信されません。",
    ),
    (
        "ja",
        "settings.languages",
        "読み上げは標準中国語、広東語、英語、日本語、韓国語、マレー語、アラビア語、インドネシア語、タイ語、ベトナム語に対応し、言語は返信の文章から自動で判別されます。",
    ),
    ("ja", "settings.guide", "音声合成ガイド"),
    ("ja", "settings.guideUrl", "https://api-docs.deepseek.com/guides/tts"),
    ("ja", "settings.voice", "音声"),
    ("ja", "settings.sample", "試聴"),
    ("ja", "settings.sampleStop", "試聴を停止"),
    ("ja", "settings.sampleLanguage", "ja"),
    ("ja", "settings.voiceFailed", "音声を保存できませんでした。しばらくしてからもう一度お試しください"),
    ("ja", "voice.stella", "Stella（女性）"),
    ("ja", "voice.tide", "Tide（男性）"),
    ("ja", "sample.unavailable", "試聴できませんでした。音声合成サービスは現在利用できません"),
    ("ja", "sample.credential", "試聴できませんでした。DeepSeek のサインイン、API Key、残高を確認してください"),
    ("es", "read", "Leer en voz alta"),
    ("es", "stop", "Detener la lectura"),
    ("es", "notice.no-text", "Esta respuesta no tiene texto para leer en voz alta"),
    ("es", "notice.failed", "La lectura se interrumpió. Vuelve a pulsar Leer en voz alta para continuar"),
    (
        "es",
        "notice.rate-limited",
        "Demasiadas solicitudes de síntesis de voz. Vuelve a pulsar Leer en voz alta en un momento para continuar",
    ),
    (
        "es",
        "notice.service-unavailable",
        "La síntesis de voz no está disponible ahora. Vuelve a pulsar Leer en voz alta en un momento para continuar",
    ),
    (
        "es",
        "notice.timeout",
        "La síntesis de voz agotó el tiempo de espera. Vuelve a pulsar Leer en voz alta para continuar",
    ),
    ("es", "notice.service-error", "La síntesis de voz falló. Vuelve a pulsar Leer en voz alta para continuar"),
    ("es", "notice.sign-in-required", "La lectura en voz alta requiere iniciar sesión en DeepSeek o una API Key"),
    ("es", "notice.api-key-invalid", "La DeepSeek API Key no es válida. Cámbiala en la configuración de modelos"),
    ("es", "notice.quota-exceeded", "El saldo de DeepSeek es insuficiente para continuar la lectura"),
    ("es", "notice.text-rejected", "Este contenido no se puede leer en voz alta"),
    (
        "es",
        "settings.signInRequired",
        "Inicia sesión en DeepSeek o configura una API Key para mostrar el botón Leer en voz alta debajo de las respuestas",
    ),
    ("es", "settings.signIn", "Iniciar sesión en DeepSeek"),
    (
        "es",
        "settings.unavailable",
        "La síntesis de voz no está lista, así que las respuestas aún no se pueden leer en voz alta",
    ),
    (
        "es",
        "settings.billing",
        "La lectura en voz alta usa la síntesis de voz en la nube de DeepSeek y se factura por carácter enviado a tu cuenta de DeepSeek o API Key. La respuesta se envía por segmentos, y al detener la lectura no se envían más segmentos.",
    ),
    (
        "es",
        "settings.languages",
        "La lectura admite mandarín, cantonés, inglés, japonés, coreano, malayo, árabe, indonesio, tailandés y vietnamita. El idioma se detecta a partir del texto de la respuesta.",
    ),
    ("es", "settings.guide", "Guía de síntesis de voz"),
    ("es", "settings.guideUrl", "https://api-docs.deepseek.com/guides/tts"),
    ("es", "settings.voice", "Voz"),
    ("es", "settings.sample", "Escuchar"),
    ("es", "settings.sampleStop", "Detener"),
    ("es", "settings.sampleLanguage", "en"),
    ("es", "settings.voiceFailed", "No se guardó la voz. Inténtalo de nuevo en un momento"),
    ("es", "voice.stella", "Stella (femenina)"),
    ("es", "voice.tide", "Tide (masculina)"),
    (
        "es",
        "sample.unavailable",
        "No se pudo reproducir la muestra. La síntesis de voz no está disponible en este momento",
    ),
    (
        "es",
        "sample.credential",
        "No se pudo reproducir la muestra. Comprueba tu inicio de sesión en DeepSeek, la API Key o el saldo",
    ),
    ("fr", "read", "Lire à voix haute"),
    ("fr", "stop", "Arrêter la lecture"),
    ("fr", "notice.no-text", "Cette réponse ne contient aucun texte à lire à voix haute"),
    ("fr", "notice.failed", "La lecture a été interrompue. Sélectionnez de nouveau Lire à voix haute pour continuer"),
    (
        "fr",
        "notice.rate-limited",
        "Trop de demandes de synthèse vocale. Sélectionnez de nouveau Lire à voix haute dans un instant pour continuer",
    ),
    (
        "fr",
        "notice.service-unavailable",
        "La synthèse vocale est indisponible pour le moment. Sélectionnez de nouveau Lire à voix haute dans un instant pour continuer",
    ),
    ("fr", "notice.timeout", "La synthèse vocale a expiré. Sélectionnez de nouveau Lire à voix haute pour continuer"),
    (
        "fr",
        "notice.service-error",
        "La synthèse vocale a échoué. Sélectionnez de nouveau Lire à voix haute pour continuer",
    ),
    (
        "fr",
        "notice.sign-in-required",
        "La lecture à voix haute nécessite une connexion à un compte DeepSeek ou une API Key",
    ),
    ("fr", "notice.api-key-invalid", "La DeepSeek API Key est invalide. Remplacez-la dans les paramètres des modèles"),
    ("fr", "notice.quota-exceeded", "Le solde DeepSeek est insuffisant pour poursuivre la lecture"),
    ("fr", "notice.text-rejected", "Ce contenu ne peut pas être lu à voix haute"),
    (
        "fr",
        "settings.signInRequired",
        "Connectez-vous à DeepSeek ou configurez une API Key pour afficher le bouton Lire à voix haute sous les réponses",
    ),
    ("fr", "settings.signIn", "Se connecter à DeepSeek"),
    (
        "fr",
        "settings.unavailable",
        "La synthèse vocale n’est pas prête : les réponses ne peuvent pas encore être lues à voix haute",
    ),
    (
        "fr",
        "settings.billing",
        "La lecture à voix haute utilise la synthèse vocale cloud de DeepSeek, facturée par caractère envoyé à votre compte DeepSeek ou à votre API Key. La réponse est envoyée segment par segment, et l’arrêt de la lecture n’envoie aucun autre segment.",
    ),
    (
        "fr",
        "settings.languages",
        "La lecture prend en charge le mandarin, le cantonais, l’anglais, le japonais, le coréen, le malais, l’arabe, l’indonésien, le thaï et le vietnamien. La langue est détectée à partir du texte de la réponse.",
    ),
    ("fr", "settings.guide", "Guide de la synthèse vocale"),
    ("fr", "settings.guideUrl", "https://api-docs.deepseek.com/guides/tts"),
    ("fr", "settings.voice", "Voix"),
    ("fr", "settings.sample", "Écouter"),
    ("fr", "settings.sampleStop", "Arrêter"),
    ("fr", "settings.sampleLanguage", "en"),
    ("fr", "settings.voiceFailed", "La voix n’a pas été enregistrée. Réessayez dans un instant"),
    ("fr", "voice.stella", "Stella (féminine)"),
    ("fr", "voice.tide", "Tide (masculine)"),
    ("fr", "sample.unavailable", "Impossible de lire l’extrait. La synthèse vocale est indisponible pour le moment"),
    (
        "fr",
        "sample.credential",
        "Impossible de lire l’extrait. Vérifiez votre connexion à DeepSeek, votre API Key ou votre solde",
    ),
    ("de", "read", "Vorlesen"),
    ("de", "stop", "Vorlesen beenden"),
    ("de", "notice.no-text", "Diese Antwort enthält keinen Text zum Vorlesen"),
    ("de", "notice.failed", "Das Vorlesen wurde unterbrochen. Wähle erneut Vorlesen, um fortzufahren"),
    (
        "de",
        "notice.rate-limited",
        "Zu viele Anfragen an die Sprachsynthese. Wähle gleich erneut Vorlesen, um fortzufahren",
    ),
    (
        "de",
        "notice.service-unavailable",
        "Die Sprachsynthese ist derzeit nicht verfügbar. Wähle gleich erneut Vorlesen, um fortzufahren",
    ),
    ("de", "notice.timeout", "Zeitüberschreitung bei der Sprachsynthese. Wähle erneut Vorlesen, um fortzufahren"),
    ("de", "notice.service-error", "Die Sprachsynthese ist fehlgeschlagen. Wähle erneut Vorlesen, um fortzufahren"),
    ("de", "notice.sign-in-required", "Zum Vorlesen ist eine Anmeldung bei DeepSeek oder ein API Key erforderlich"),
    ("de", "notice.api-key-invalid", "Der DeepSeek API Key ist ungültig. Ersetze ihn in den Modelleinstellungen"),
    ("de", "notice.quota-exceeded", "Das DeepSeek-Guthaben reicht nicht aus, um weiter vorzulesen"),
    ("de", "notice.text-rejected", "Dieser Inhalt kann nicht vorgelesen werden"),
    (
        "de",
        "settings.signInRequired",
        "Melde dich bei DeepSeek an oder richte einen API Key ein, damit die Schaltfläche Vorlesen unter Antworten erscheint",
    ),
    ("de", "settings.signIn", "Bei DeepSeek anmelden"),
    (
        "de",
        "settings.unavailable",
        "Die Sprachsynthese ist nicht bereit, daher können Antworten noch nicht vorgelesen werden",
    ),
    (
        "de",
        "settings.billing",
        "Vorlesen nutzt die Cloud-Sprachsynthese von DeepSeek und wird pro übermitteltem Zeichen über dein DeepSeek-Konto oder deinen API Key abgerechnet. Eine Antwort wird abschnittsweise übermittelt, und nach dem Beenden werden keine weiteren Abschnitte übermittelt.",
    ),
    (
        "de",
        "settings.languages",
        "Vorlesen unterstützt Mandarin, Kantonesisch, Englisch, Japanisch, Koreanisch, Malaiisch, Arabisch, Indonesisch, Thai und Vietnamesisch. Die Sprache wird aus dem Text der Antwort erkannt.",
    ),
    ("de", "settings.guide", "Leitfaden zur Sprachsynthese"),
    ("de", "settings.guideUrl", "https://api-docs.deepseek.com/guides/tts"),
    ("de", "settings.voice", "Stimme"),
    ("de", "settings.sample", "Anhören"),
    ("de", "settings.sampleStop", "Stoppen"),
    ("de", "settings.sampleLanguage", "en"),
    ("de", "settings.voiceFailed", "Die Stimme wurde nicht gespeichert. Versuche es gleich noch einmal"),
    ("de", "voice.stella", "Stella (weiblich)"),
    ("de", "voice.tide", "Tide (männlich)"),
    (
        "de",
        "sample.unavailable",
        "Die Hörprobe konnte nicht abgespielt werden. Die Sprachsynthese ist gerade nicht verfügbar",
    ),
    (
        "de",
        "sample.credential",
        "Die Hörprobe konnte nicht abgespielt werden. Prüfe deine DeepSeek-Anmeldung, den API Key oder dein Guthaben",
    ),
    ("ru", "read", "Прочитать вслух"),
    ("ru", "stop", "Остановить чтение"),
    ("ru", "notice.no-text", "В этом ответе нет текста для чтения вслух"),
    ("ru", "notice.failed", "Чтение прервано. Нажмите «Прочитать вслух» ещё раз, чтобы продолжить"),
    (
        "ru",
        "notice.rate-limited",
        "Слишком много запросов на синтез речи. Чуть позже нажмите «Прочитать вслух» ещё раз, чтобы продолжить",
    ),
    (
        "ru",
        "notice.service-unavailable",
        "Синтез речи сейчас недоступен. Чуть позже нажмите «Прочитать вслух» ещё раз, чтобы продолжить",
    ),
    (
        "ru",
        "notice.timeout",
        "Время ожидания синтеза речи истекло. Нажмите «Прочитать вслух» ещё раз, чтобы продолжить",
    ),
    ("ru", "notice.service-error", "Ошибка синтеза речи. Нажмите «Прочитать вслух» ещё раз, чтобы продолжить"),
    ("ru", "notice.sign-in-required", "Для чтения вслух нужен вход в аккаунт DeepSeek или ключ API"),
    ("ru", "notice.api-key-invalid", "Ключ API DeepSeek недействителен. Замените его в настройках моделей"),
    ("ru", "notice.quota-exceeded", "На балансе DeepSeek недостаточно средств, чтобы продолжить чтение"),
    ("ru", "notice.text-rejected", "Это содержимое нельзя прочитать вслух"),
    (
        "ru",
        "settings.signInRequired",
        "Войдите в DeepSeek или настройте ключ API, чтобы под ответами появилась кнопка «Прочитать вслух»",
    ),
    ("ru", "settings.signIn", "Войти в DeepSeek"),
    ("ru", "settings.unavailable", "Синтез речи не готов, поэтому ответы пока нельзя прочитать вслух"),
    (
        "ru",
        "settings.billing",
        "Чтение вслух использует облачный синтез речи DeepSeek и оплачивается за каждый отправленный символ с аккаунта DeepSeek или по ключу API. Ответ отправляется по сегментам, и после остановки чтения следующие сегменты не отправляются.",
    ),
    (
        "ru",
        "settings.languages",
        "Чтение поддерживает путунхуа, кантонский, английский, японский, корейский, малайский, арабский, индонезийский, тайский и вьетнамский языки. Язык определяется по тексту ответа.",
    ),
    ("ru", "settings.guide", "Руководство по синтезу речи"),
    ("ru", "settings.guideUrl", "https://api-docs.deepseek.com/guides/tts"),
    ("ru", "settings.voice", "Голос"),
    ("ru", "settings.sample", "Прослушать"),
    ("ru", "settings.sampleStop", "Остановить"),
    ("ru", "settings.sampleLanguage", "en"),
    ("ru", "settings.voiceFailed", "Голос не сохранён. Повторите попытку чуть позже"),
    ("ru", "voice.stella", "Stella (женский)"),
    ("ru", "voice.tide", "Tide (мужской)"),
    ("ru", "sample.unavailable", "Не удалось воспроизвести образец. Синтез речи сейчас недоступен"),
    ("ru", "sample.credential", "Не удалось воспроизвести образец. Проверьте вход в DeepSeek, ключ API или баланс"),
    ("pt", "read", "Ler em voz alta"),
    ("pt", "stop", "Parar a leitura"),
    ("pt", "notice.no-text", "Esta resposta não tem texto para ler em voz alta"),
    ("pt", "notice.failed", "A leitura foi interrompida. Selecione Ler em voz alta novamente para continuar"),
    (
        "pt",
        "notice.rate-limited",
        "Demasiados pedidos de síntese de voz. Selecione Ler em voz alta novamente daqui a pouco para continuar",
    ),
    (
        "pt",
        "notice.service-unavailable",
        "A síntese de voz está indisponível neste momento. Selecione Ler em voz alta novamente daqui a pouco para continuar",
    ),
    (
        "pt",
        "notice.timeout",
        "A síntese de voz excedeu o tempo limite. Selecione Ler em voz alta novamente para continuar",
    ),
    ("pt", "notice.service-error", "A síntese de voz falhou. Selecione Ler em voz alta novamente para continuar"),
    (
        "pt",
        "notice.sign-in-required",
        "A leitura em voz alta requer o início de sessão numa conta DeepSeek ou uma API Key",
    ),
    ("pt", "notice.api-key-invalid", "A DeepSeek API Key é inválida. Substitua-a nas definições de modelos"),
    ("pt", "notice.quota-exceeded", "O saldo da DeepSeek é insuficiente para continuar a leitura"),
    ("pt", "notice.text-rejected", "Este conteúdo não pode ser lido em voz alta"),
    (
        "pt",
        "settings.signInRequired",
        "Inicie sessão na DeepSeek ou configure uma API Key para mostrar o botão Ler em voz alta por baixo das respostas",
    ),
    ("pt", "settings.signIn", "Iniciar sessão na DeepSeek"),
    (
        "pt",
        "settings.unavailable",
        "A síntese de voz não está pronta, por isso as respostas ainda não podem ser lidas em voz alta",
    ),
    (
        "pt",
        "settings.billing",
        "A leitura em voz alta usa a síntese de voz na nuvem da DeepSeek e é faturada por carácter enviado à sua conta DeepSeek ou API Key. A resposta é enviada segmento a segmento, e parar a leitura não envia mais segmentos.",
    ),
    (
        "pt",
        "settings.languages",
        "A leitura suporta mandarim, cantonês, inglês, japonês, coreano, malaio, árabe, indonésio, tailandês e vietnamita. O idioma é detetado a partir do texto da resposta.",
    ),
    ("pt", "settings.guide", "Guia de síntese de voz"),
    ("pt", "settings.guideUrl", "https://api-docs.deepseek.com/guides/tts"),
    ("pt", "settings.voice", "Voz"),
    ("pt", "settings.sample", "Ouvir"),
    ("pt", "settings.sampleStop", "Parar"),
    ("pt", "settings.sampleLanguage", "en"),
    ("pt", "settings.voiceFailed", "A voz não foi guardada. Tente novamente dentro de momentos"),
    ("pt", "voice.stella", "Stella (feminina)"),
    ("pt", "voice.tide", "Tide (masculina)"),
    (
        "pt",
        "sample.unavailable",
        "Não foi possível reproduzir a amostra. A síntese de voz está indisponível neste momento",
    ),
    (
        "pt",
        "sample.credential",
        "Não foi possível reproduzir a amostra. Verifique o início de sessão na DeepSeek, a API Key ou o saldo",
    ),
];

/// Translate one key in `language` (primary subtag), falling back to English.
pub(super) fn copy(language: &str, key: &str) -> String {
    let primary = language.split(['-', '_']).next().unwrap_or(language);
    let find = |lang: &str| COPY.iter().find(|(l, k, _)| *l == lang && *k == key).map(|(_, _, v)| *v);
    find(primary).or_else(|| find("en")).unwrap_or(key).to_owned()
}

fn language(cx: &App) -> String {
    cx.global::<Catalog>().locale().code().to_owned()
}

/// Oracle `VOICE_NAMES`.
fn voice_name(voice: &str, language: &str) -> String {
    match voice {
        "stella" => copy(language, "voice.stella"),
        "tide" => copy(language, "voice.tide"),
        other => other.to_owned(),
    }
}

/// Oracle `ReadAloudState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum State {
    Ready,
    SignInRequired,
    #[default]
    Unavailable,
}

/// Oracle `ReadAloudSynthesis`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Synthesis {
    pub voices: Vec<String>,
    pub voice: String,
    pub sample_rate: u32,
}

/// Oracle `ReadAloudStatus`: `unavailable` without voices until the first report and while the stream is down.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub(super) struct Status {
    pub state: State,
    #[serde(default)]
    pub synthesis: Option<Synthesis>,
}

/// Oracle `CREDENTIAL`: audition failures the credential hint explains.
const CREDENTIAL: [&str; 3] = ["sign-in-required", "api-key-invalid", "quota-exceeded"];
/// Oracle `HOLD_MS` of both notices.
const HOLD_MS: u64 = 6_000;
/// Reopening a failed status stream backs off.
const RETRY_BASE_MS: u64 = 1_000;
const RETRY_MAX_MS: u64 = 30_000;

/// Whether a stream failure means the Host does not serve read aloud at all: the bundle is off.
fn unavailable(error: &str) -> bool {
    error.contains("no active Remote method exports this endpoint") || error.contains("requires owner access")
}

fn failure_of(error: UnaryFailure) -> Failure {
    match error {
        UnaryFailure::Remote(remote) => Failure { remote: Some(remote) },
        UnaryFailure::Transport(message) => {
            log::debug!("read aloud: request failed before the Host answered: {message}");
            Failure { remote: None }
        }
    }
}

/// Host calls through the Remote transport, timers and spawning on the GPUI executors.
struct HostPorts {
    foreground: ForegroundExecutor,
    background: BackgroundExecutor,
}

/// PCM frames of one finite stream; dropping the stream closes it.
fn frames(endpoint: &'static str, args: Value) -> LocalBoxStream<'static, Result<Vec<u8>, Failure>> {
    let (sender, receiver) = futures::channel::mpsc::unbounded();
    let (remote_sender, error_sender, end_sender) = (sender.clone(), sender.clone(), sender.clone());
    let mux = Mux::open_finite_remote(
        endpoint,
        args,
        move |value| {
            let pcm = value
                .get("pcm")
                .and_then(Value::as_str)
                .and_then(|pcm| base64::engine::general_purpose::STANDARD.decode(pcm).ok());
            let _ = sender.unbounded_send(pcm.ok_or(Failure { remote: None }));
        },
        move |remote| {
            let _ = remote_sender.unbounded_send(Err(Failure { remote: Some(remote) }));
            remote_sender.close_channel();
        },
        move |error| {
            log::debug!("read aloud: {endpoint} stopped: {error}");
            let _ = error_sender.unbounded_send(Err(Failure { remote: None }));
            error_sender.close_channel();
        },
        move || end_sender.close_channel(),
    );
    match mux {
        Ok(mux) => receiver
            .map(move |frame| {
                let _open = &mux;
                frame
            })
            .boxed_local(),
        Err(error) => {
            log::debug!("read aloud: {endpoint} could not open: {error}");
            futures::stream::once(async { Err(Failure { remote: None }) }).boxed_local()
        }
    }
}

impl Ports for HostPorts {
    fn plan(&self, target: &Target) -> LocalBoxFuture<'static, Result<Plan, Failure>> {
        let args = json!({ "target": target });
        Box::pin(async move {
            match crate::transport::unary_result::<Plan>("readAloud/plan", args).await {
                Ok(Some(plan)) => Ok(plan),
                Ok(None) => Err(Failure { remote: None }),
                Err(error) => Err(failure_of(error)),
            }
        })
    }

    fn synthesize(&self, request: Value) -> LocalBoxStream<'static, Result<Vec<u8>, Failure>> {
        frames("readAloud/synthesize", json!({ "request": request }))
    }

    fn sample(&self, voice: &str, language: &str) -> LocalBoxStream<'static, Result<Vec<u8>, Failure>> {
        frames("readAloud/sample", json!({ "request": { "voice": voice, "language": language } }))
    }

    fn player(&self) -> Box<dyn Player> {
        player::player()
    }

    fn sleep(&self, ms: f64) -> LocalBoxFuture<'static, ()> {
        let timer = self.background.timer(Duration::from_secs_f64(ms.max(0.0) / 1_000.0));
        Box::pin(timer)
    }

    fn spawn(&self, task: LocalBoxFuture<'static, ()>) {
        self.foreground.spawn(task).detach();
    }
}

/// The status mirror and the reader every read-aloud control shares (oracle `mount.ts`).
pub(super) struct ReadAloud {
    hero: WeakEntity<Hero>,
    status: Status,
    reader: Reader,
    failures: u32,
    /// Counts status streams, so callbacks of a replaced stream are ignored.
    generation: u64,
    _mux: Option<Mux>,
}

struct Shared(Entity<ReadAloud>);

impl Global for Shared {}

/// Create the shared state and start following the Host's read-aloud status. A window opened later shares the same
/// state, so a reading started in an earlier window can still be stopped; sign-in then opens in the newest window.
/// A side chat is not a window (`main` is false) and shows no sign-in.
pub(super) fn install(hero: WeakEntity<Hero>, main: bool, cx: &mut App) -> Entity<ReadAloud> {
    if let Some(entity) = cx.try_global::<Shared>().map(|shared| shared.0.clone()) {
        if main {
            entity.update(cx, |this, _| this.hero = hero);
        }
        return entity;
    }
    let entity = cx.new(|cx| {
        let ports = Rc::new(HostPorts {
            foreground: cx.foreground_executor().clone(),
            background: cx.background_executor().clone(),
        });
        let reader = Reader::new(ports);
        let owner = cx.weak_entity();
        let async_cx = cx.to_async();
        let foreground = cx.foreground_executor().clone();
        // Reader changes can arrive while another entity is being updated, so the notification is deferred.
        reader.on_change(Rc::new(move || {
            let owner = owner.clone();
            let async_cx = async_cx.clone();
            foreground
                .spawn(async move {
                    let _ = async_cx.update(|cx| owner.update(cx, |_, cx| cx.notify()));
                })
                .detach();
        }));
        let mut read_aloud =
            ReadAloud { hero, status: Status::default(), reader, failures: 0, generation: 0, _mux: None };
        read_aloud.follow(cx);
        read_aloud
    });
    cx.set_global(Shared(entity.clone()));
    entity
}

fn shared(cx: &App) -> Option<&ReadAloud> {
    cx.try_global::<Shared>().map(|shared| shared.0.read(cx))
}

/// The bundle was switched on or off: follow the status again at once.
pub(super) fn bundle_changed(cx: &mut App) {
    if let Some(entity) = cx.try_global::<Shared>().map(|shared| shared.0.clone()) {
        entity.update(cx, |this, cx| {
            this.failures = 0;
            this.follow(cx);
        });
    }
}

/// Start or stop reading one message; a message whose reading was interrupted continues.
pub(super) fn toggle(session_id: &str, message_id: &str, cx: &App) {
    if let Some(read_aloud) = shared(cx) {
        read_aloud.reader.toggle(Target { session_id: session_id.to_owned(), message_id: message_id.to_owned() });
    }
}

/// Stop and forget everything read aloud holds for a Session the user left.
pub(super) fn leave(session_id: &str, cx: &App) {
    if let Some(read_aloud) = shared(cx) {
        read_aloud.reader.leave(session_id);
    }
}

/// The phase of this message's reading; `None` while no control is offered. The control is offered while synthesis
/// is ready, and stays while this message is being read so the reading can always be stopped.
fn action(session_id: &str, message_id: &str, cx: &App) -> Option<Option<Phase>> {
    let read_aloud = shared(cx)?;
    let phase = read_aloud
        .reader
        .state()
        .reading
        .filter(|(target, _)| target.session_id == session_id && target.message_id == message_id)
        .map(|(_, phase)| phase);
    (read_aloud.status.state == State::Ready || phase.is_some()).then_some(phase)
}

impl ReadAloud {
    /// Open the status stream; while it is down the status reads `unavailable` and the stream reopens after a backoff.
    fn follow(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let (owner, error_owner) = (cx.weak_entity(), cx.weak_entity());
        let (item_cx, error_cx) = (cx.to_async(), cx.to_async());
        self._mux = None;
        let mux = Mux::open(
            &[("readAloud/follow", json!({}))],
            move |_, value| {
                let _ = item_cx.update(|cx| {
                    owner.update(cx, |this, cx| {
                        if this.generation != generation {
                            return;
                        }
                        match serde_json::from_value::<Status>(value) {
                            Ok(status) => {
                                this.failures = 0;
                                this.status = status;
                                cx.notify();
                            }
                            Err(error) => log::warn!("readAloud/follow sent a status this client cannot read: {error}"),
                        }
                    })
                });
            },
            move |error| {
                let _ = error_cx.update(|cx| {
                    error_owner.update(cx, |this, cx| {
                        if this.generation == generation {
                            log::debug!("read aloud: status stream stopped: {error}");
                            this.retry(unavailable(&error), cx);
                        }
                    })
                });
            },
        );
        match mux {
            Ok(mux) => self._mux = Some(mux),
            Err(error) => {
                log::debug!("read aloud: status stream could not open: {error}");
                self.retry(false, cx);
            }
        }
    }

    /// A Host without the bundle is asked again at the longest interval; the Plugins page also refollows when the
    /// bundle is switched.
    fn retry(&mut self, unserved: bool, cx: &mut Context<Self>) {
        self._mux = None;
        self.status = Status::default();
        cx.notify();
        let delay = if unserved {
            RETRY_MAX_MS
        } else {
            RETRY_MAX_MS.min(RETRY_BASE_MS.saturating_mul(1u64 << self.failures.min(16)))
        };
        self.failures += 1;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(delay)).await;
            let _ = this.update(cx, |this, cx| {
                if this.generation == generation {
                    this.follow(cx);
                }
            });
        })
        .detach();
    }

    fn reader_state(&self) -> ReaderState {
        self.reader.state()
    }
}

/// Toasts for new notices: a reading notice over the composer of its own Session, an audition notice over the window.
pub(super) fn show_notices(hero: &mut Hero, entity: &Entity<ReadAloud>, window: &mut Window, cx: &mut Context<Hero>) {
    let state = entity.read(cx).reader_state();
    let language = language(cx);
    if let Some(notice) = state.notice {
        let here =
            notice.target.as_ref().is_some_and(|target| hero.turn.session.as_deref() == Some(&target.session_id));
        if here {
            let text = copy(&language, &format!("notice.{}", notice.kind));
            hero.show_held_warning_toast(text.into(), true, HOLD_MS, window, cx);
            entity.read(cx).reader.dismiss_notice(notice.seq);
        } else if !hero.embedded() {
            // A side chat may be the one that shows it, and it looks after this view.
            let entity = entity.clone();
            cx.defer(move |cx| entity.read(cx).reader.dismiss_notice(notice.seq));
        }
    }
    if let Some(notice) = state.sample_notice {
        let key = if CREDENTIAL.contains(&notice.kind.as_str()) { "sample.credential" } else { "sample.unavailable" };
        hero.show_held_warning_toast(copy(&language, key).into(), false, HOLD_MS, window, cx);
        entity.read(cx).reader.dismiss_sample_notice(notice.seq);
    }
}

fn ease_in_out(x: f32) -> f32 {
    dsh_client_ui_core::layout::metrics::motion::cubic_bezier((0.42, 0.0, 0.58, 1.0), x)
}

/// Oracle `read-aloud-loading`: 0.3 at 0%, 60% and 100%, 1 at 30%, eased in and out between.
fn loading_opacity(t: f32) -> f32 {
    let t = t.rem_euclid(1.0);
    if t < 0.3 {
        0.3 + 0.7 * ease_in_out(t / 0.3)
    } else if t < 0.6 {
        1.0 - 0.7 * ease_in_out((t - 0.3) / 0.3)
    } else {
        0.3
    }
}

/// Oracle `read-aloud-wave`: full height at 0% and 100%, 0.4 at 50%, eased in and out between.
fn wave_scale(t: f32) -> f32 {
    let t = t.rem_euclid(1.0);
    if t < 0.5 { 1.0 - 0.6 * ease_in_out(t / 0.5) } else { 0.4 + 0.6 * ease_in_out((t - 0.5) / 0.5) }
}

/// Oracle `ReadControl`: a speaker while idle, four pulsing bars from the click until sound, and a moving waveform
/// while audio plays. The tooltip names the next action: `labels` holds the idle and the busy label.
pub(super) fn control(
    id: SharedString,
    phase: Option<Phase>,
    labels: (String, String),
    disabled: bool,
    font_delta: f32,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let label = if phase.is_none() { labels.0 } else { labels.1 };
    // The waveform keeps the business color with and without hover, so a reading in progress stands out.
    let color = if phase == Some(Phase::Playing) { p.alias_state_business_primary } else { p.alias_label_tertiary };
    let reduced = super::motion::reduced();
    let glyph = match phase {
        // The speaker takes the button's text color, so hover turns it secondary as rc.3's `currentColor` does.
        None => icon("speaker-outline").size(16.0 + font_delta).into_any_element(),
        Some(Phase::Loading) => div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .gap(px(2.0))
            .children((0..4).map(|bar| {
                let dot = div().w(px(2.0)).h(px(5.0)).rounded(px(1.0)).bg(color);
                if reduced {
                    return dot.opacity(0.6).into_any_element();
                }
                let delay = bar as f32 * 0.15;
                dot.with_animation(
                    SharedString::from(format!("{id}-loading-{bar}")),
                    Animation::new(Duration::from_secs(1)).repeat(),
                    move |dot, t| dot.opacity(loading_opacity(t - delay)),
                )
                .into_any_element()
            }))
            .into_any_element(),
        Some(Phase::Playing) => div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .gap(px(1.5))
            .children([5.0_f32, 9.0, 14.0, 9.0, 5.0].into_iter().enumerate().map(|(bar, height)| {
                let line = div().w(px(1.5)).h(px(height)).rounded(px(1.0)).bg(color);
                if reduced {
                    return line.into_any_element();
                }
                // Oracle delays 0, -0.72, -0.54, -0.36 and -0.18 s of a 0.9 s cycle.
                let lead = [0.0_f32, 0.72, 0.54, 0.36, 0.18][bar] / 0.9;
                line.with_animation(
                    SharedString::from(format!("{id}-wave-{bar}")),
                    Animation::new(Duration::from_millis(900)).repeat(),
                    move |line, t| line.h(px(height * wave_scale(t + lead))),
                )
                .into_any_element()
            }))
            .into_any_element(),
    };
    let base = div()
        .id(id.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0 + font_delta))
        .rounded(px(radius::SM))
        .text_color(color)
        .child(glyph)
        .child(hint(format!("{id}-hint"), label, Side::Bottom).live());
    if disabled {
        base.opacity(0.4).into_any_element()
    } else {
        let (hover, secondary) = (p.alias_interactive_bg_hover, p.alias_label_secondary);
        let playing = phase == Some(Phase::Playing);
        base.cursor_pointer()
            .hover(move |style| {
                let style = style.bg(hover);
                if playing { style } else { style.text_color(secondary) }
            })
            .on_click(move |_, window, cx| on_toggle(window, cx))
            .into_any_element()
    }
}

/// One reply's control in the action row (oracle `ReadAloudAction`), or `None` while a reading cannot start.
pub(super) fn reply_action(
    key: &str,
    session_id: Option<&str>,
    message_id: Option<&str>,
    font_delta: f32,
    cx: &App,
) -> Option<AnyElement> {
    let (session_id, message_id) = (session_id?.to_owned(), message_id?.to_owned());
    let phase = action(&session_id, &message_id, cx)?;
    let language = language(cx);
    Some(control(
        format!("{key}-read-aloud").into(),
        phase,
        (copy(&language, "read"), copy(&language, "stop")),
        false,
        font_delta,
        move |_, cx| toggle(&session_id, &message_id, cx),
        cx,
    ))
}

/// The voice preference in the bundle details (oracle `ReadAloudSettings`).
pub(super) struct ReadAloudSettings {
    shared: Entity<ReadAloud>,
    reader: Reader,
    menu_open: bool,
    saving: bool,
    unsaved: bool,
}

impl ReadAloudSettings {
    /// The card, or `None` until the shared state is installed.
    pub(super) fn open(cx: &mut App) -> Option<Entity<Self>> {
        let shared = cx.try_global::<Shared>()?.0.clone();
        Some(cx.new(|cx| {
            cx.observe(&shared, |_, _, cx| cx.notify()).detach();
            let reader = shared.read(cx).reader.clone();
            Self { shared, reader, menu_open: false, saving: false, unsaved: false }
        }))
    }

    fn choose(&mut self, voice: String, cx: &mut Context<Self>) {
        self.saving = true;
        self.unsaved = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = crate::transport::unary_result::<serde::de::IgnoredAny>(
                "readAloud/configure",
                json!({ "selection": { "voice": voice } }),
            )
            .await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                // The Host kept the earlier voice and the status stream still reports it; the line below says so.
                this.unsaved = result.is_err();
                cx.notify();
            });
        })
        .detach();
    }

    fn voice_row(&self, synthesis: &Synthesis, ready: bool, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let options = synthesis
            .voices
            .iter()
            .map(|voice| MenuItem::new(voice.clone(), voice_name(voice, language)))
            .collect::<Vec<_>>();
        let anchor = div()
            .id("read-aloud-voice")
            .flex()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_w_0()
            .h(px(32.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .border(px(0.5))
            .border_color(p.alias_border_l1)
            .child(div().flex_1().min_w_0().truncate().child(voice_name(&synthesis.voice, language)))
            .child(icon("chevron-down-outline").size(12.0));
        let anchor = if self.saving {
            anchor.opacity(0.5).into_any_element()
        } else {
            anchor
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.menu_open = !this.menu_open;
                    cx.notify();
                }))
                .into_any_element()
        };
        let (close, select) = (cx.entity(), cx.entity());
        let current = synthesis.voice.clone();
        let menu = Menu::new(self.menu_open && !self.saving, anchor, move |_, cx| {
            close.update(cx, |this, cx| {
                this.menu_open = false;
                cx.notify();
            });
        })
        .compact(true)
        .portal(true)
        .items(options.into_iter().map(MenuEntry::from).collect::<Vec<_>>())
        .selected_id(Some(current.as_str()))
        .on_select(move |value, _, cx| {
            let value = value.to_owned();
            select.update(cx, |this, cx| {
                this.menu_open = false;
                this.choose(value, cx);
            });
        });
        let sample = synthesis.clone();
        let reader = self.reader.clone();
        let sample_language = copy(language, "settings.sampleLanguage");
        let audition = control(
            "read-aloud-sample".into(),
            self.reader.state().sample.map(|(_, phase)| phase),
            (copy(language, "settings.sample"), copy(language, "settings.sampleStop")),
            !ready,
            0.0,
            move |_, _| reader.toggle_sample(sample.voice.clone(), sample_language.clone(), sample.sample_rate),
            cx,
        );
        let row = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(div().w(px(100.0)).flex_none().child(copy(language, "settings.voice")))
            .child(div().id("read-aloud-voice-field").flex_1().min_w(px(120.0)).max_w(px(280.0)).child(menu))
            .child(audition);
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(row)
            .when(self.unsaved, |column| {
                column.child(
                    div()
                        .ml(px(112.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_state_error_primary)
                        .child(copy(language, "settings.voiceFailed")),
                )
            })
            .into_any_element()
    }
}

impl Drop for ReadAloudSettings {
    /// Leaving the details ends the audition: no control for it remains on screen.
    fn drop(&mut self) {
        self.reader.stop_sample();
    }
}

impl Render for ReadAloudSettings {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let language = language(cx);
        let (status, hero) = {
            let shared = self.shared.read(cx);
            (shared.status.clone(), shared.hero.clone())
        };
        let status_line = || {
            div().flex().flex_wrap().items_center().gap_x(px(12.0)).gap_y(px(8.0)).text_color(p.alias_label_secondary)
        };
        let guide = copy(&language, "settings.guideUrl");
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .pt(px(20.0))
            .pb(px(12.0))
            .text_size(px(13.0))
            .text_color(p.alias_label_primary)
            .when(status.state == State::SignInRequired, |card| {
                let sign_in: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                    let _ = hero.update(cx, |hero, cx| hero.open_sign_in(cx));
                });
                card.child(status_line().child(copy(&language, "settings.signInRequired")).child(button(
                    "read-aloud-sign-in",
                    copy(&language, "settings.signIn"),
                    ButtonVariant::default(),
                    ButtonSize::Sm,
                    None,
                    false,
                    Some(sign_in),
                    cx,
                )))
            })
            .when(status.state == State::Unavailable, |card| {
                card.child(status_line().child(copy(&language, "settings.unavailable")))
            })
            .when_some(status.synthesis.clone(), |card, synthesis| {
                card.child(self.voice_row(&synthesis, status.state == State::Ready, &language, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(copy(&language, "settings.billing"))
                    .child(copy(&language, "settings.languages"))
                    .child(
                        div()
                            .id("read-aloud-guide")
                            .text_color(p.alias_link)
                            .cursor_pointer()
                            .hover(|style| style.underline())
                            .child(copy(&language, "settings.guide"))
                            .on_click(move |_, _, cx| cx.open_url(&guide)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_key() {
        let keys = COPY.iter().filter(|(language, _, _)| *language == "en").map(|(_, key, _)| *key).collect::<Vec<_>>();
        for language in ["zh", "en", "ja", "es", "fr", "de", "ru", "pt"] {
            let count = COPY.iter().filter(|(l, _, _)| *l == language).count();
            assert_eq!(count, keys.len(), "{language}");
        }
        assert_eq!(copy("en-US", "read"), "Read aloud");
        assert_eq!(copy("xx", "stop"), copy("en", "stop"));
    }

    #[test]
    fn keyframes_follow_the_oracle_curves() {
        assert!((loading_opacity(0.0) - 0.3).abs() < 1e-4);
        assert!((loading_opacity(0.3) - 1.0).abs() < 1e-4);
        assert!((loading_opacity(0.8) - 0.3).abs() < 1e-4);
        assert!((wave_scale(0.0) - 1.0).abs() < 1e-4);
        assert!((wave_scale(0.5) - 0.4).abs() < 1e-4);
        assert!((wave_scale(1.25) - wave_scale(0.25)).abs() < 1e-4);
    }

    #[test]
    fn statuses_decode_as_the_host_sends_them() {
        let status: Status = serde_json::from_value(json!({
            "state": "ready",
            "synthesis": { "voices": ["stella", "tide"], "voice": "tide", "sampleRate": 24000 }
        }))
        .unwrap();
        assert_eq!(status.state, State::Ready);
        assert_eq!(status.synthesis.unwrap().sample_rate, 24_000);
        let status: Status = serde_json::from_value(json!({ "state": "sign-in-required" })).unwrap();
        assert_eq!(status, Status { state: State::SignInRequired, synthesis: None });
    }
}
