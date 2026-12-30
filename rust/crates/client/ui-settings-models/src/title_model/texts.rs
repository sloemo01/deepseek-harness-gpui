//! The texts of the title model card.

use dsh_ui_prelude::Locale;

pub(super) struct Texts {
    pub title: &'static str,
    pub hint: &'static str,
    pub model: &'static str,
    pub effort: &'static str,
    pub retry: &'static str,
    pub primary: &'static str,
    pub default: &'static str,
    pub unavailable: &'static str,
    pub privacy: &'static str,
    pub load_failed: &'static str,
    pub conflict: &'static str,
    pub partial: &'static str,
    pub unconfirmed: &'static str,
}

const EN: Texts = Texts {
    title: "Chat titles",
    hint: "Choose the model that writes chat titles.",
    model: "Model",
    effort: "Reasoning level",
    retry: "Retry",
    primary: "Use primary model",
    default: "Default",
    unavailable: "Unavailable",
    privacy: "Title requests can go to another provider. With session log upload on, DeepSeek may also receive session events and environment details.",
    load_failed: "Could not load model settings.",
    conflict: "Model settings changed elsewhere. Reload to see the latest values.",
    partial: "Some models are unavailable",
    unconfirmed: "Could not confirm the change. Reload settings before trying again.",
};

const ZH: Texts = Texts {
    title: "对话标题",
    hint: "选择生成对话标题的模型。",
    model: "模型",
    effort: "推理等级",
    retry: "重试",
    primary: "使用主模型",
    default: "默认",
    unavailable: "不可用",
    privacy: "生成标题时，请求可能发给其他提供方。开启会话日志上传后，DeepSeek 还可能收到会话事件和环境信息。",
    load_failed: "无法加载模型设置",
    conflict: "模型设置已在其他地方更改，请重新加载以查看最新值。",
    partial: "部分模型不可用",
    unconfirmed: "无法确认是否已保存，请重新加载设置后再试",
};

const JA: Texts = Texts {
    title: "チャットのタイトル",
    hint: "チャットのタイトルを書くモデルを選びます。",
    model: "モデル",
    effort: "推論レベル",
    retry: "再試行",
    primary: "メインモデルを使う",
    default: "既定",
    unavailable: "利用不可",
    privacy: "タイトルの生成リクエストが別のプロバイダーに送信される場合があります。セッションログのアップロードが有効な場合、DeepSeek にセッションイベントや環境情報も送信されることがあります。",
    load_failed: "モデル設定を読み込めませんでした。",
    conflict: "モデル設定が別の場所で変更されました。再読み込みしてください。",
    partial: "一部のモデルを利用できません",
    unconfirmed: "変更を確認できませんでした。設定を再読み込みしてから再試行してください。",
};

const ES: Texts = Texts {
    title: "Títulos de chat",
    hint: "Elige el modelo que escribe los títulos de los chats.",
    model: "Modelo",
    effort: "Nivel de razonamiento",
    retry: "Reintentar",
    primary: "Usar modelo principal",
    default: "Predeterminado",
    unavailable: "No disponible",
    privacy: "Las solicitudes de títulos pueden enviarse a otro proveedor. Si se activa la carga de registros, DeepSeek también puede recibir eventos de sesión y datos del entorno.",
    load_failed: "No se pudo cargar la configuración del modelo.",
    conflict: "Los ajustes del modelo cambiaron en otra parte. Vuelve a cargarlos.",
    partial: "Algunos modelos no están disponibles",
    unconfirmed: "No se pudo confirmar el cambio. Recarga los ajustes antes de volver a intentarlo.",
};

const FR: Texts = Texts {
    title: "Titres des discussions",
    hint: "Choisissez le modèle qui écrit les titres des discussions.",
    model: "Modèle",
    effort: "Niveau de raisonnement",
    retry: "Réessayer",
    primary: "Utiliser le modèle principal",
    default: "Par défaut",
    unavailable: "Indisponible",
    privacy: "Un autre fournisseur peut recevoir les demandes de titre. Si l’envoi des journaux est activé, DeepSeek peut aussi recevoir des événements de session et des informations sur l’environnement.",
    load_failed: "Impossible de charger les paramètres du modèle.",
    conflict: "Les paramètres du modèle ont changé ailleurs. Rechargez-les.",
    partial: "Certains modèles sont indisponibles",
    unconfirmed: "Modification non confirmée. Rechargez les paramètres avant de réessayer.",
};

const DE: Texts = Texts {
    title: "Chat-Titel",
    hint: "Wähle das Modell, das die Chat-Titel schreibt.",
    model: "Modell",
    effort: "Denkstufe",
    retry: "Erneut versuchen",
    primary: "Hauptmodell verwenden",
    default: "Standard",
    unavailable: "Nicht verfügbar",
    privacy: "Titelanfragen können an einen anderen Anbieter gehen. Bei aktiviertem Protokollupload kann DeepSeek auch Sitzungsereignisse und Umgebungsdaten erhalten.",
    load_failed: "Die Modelleinstellungen konnten nicht geladen werden.",
    conflict: "Die Modelleinstellungen wurden an anderer Stelle geändert. Laden Sie sie neu.",
    partial: "Einige Modelle sind nicht verfügbar",
    unconfirmed: "Änderung nicht bestätigt. Laden Sie die Einstellungen vor dem nächsten Versuch neu.",
};

const RU: Texts = Texts {
    title: "Названия чатов",
    hint: "Выберите модель, которая пишет названия чатов.",
    model: "Модель",
    effort: "Уровень рассуждения",
    retry: "Повторить",
    primary: "Использовать основную модель",
    default: "По умолчанию",
    unavailable: "Недоступно",
    privacy: "Запросы заголовков могут отправляться другому провайдеру. Если включена отправка журнала, DeepSeek также может получить события сеанса и сведения о среде.",
    load_failed: "Не удалось загрузить настройки модели.",
    conflict: "Настройки модели изменены в другом месте. Загрузите их заново.",
    partial: "Некоторые модели недоступны",
    unconfirmed: "Изменение не подтверждено. Обновите настройки и повторите попытку.",
};

const PT: Texts = Texts {
    title: "Títulos de conversas",
    hint: "Escolha o modelo que escreve os títulos das conversas.",
    model: "Modelo",
    effort: "Nível de raciocínio",
    retry: "Tentar novamente",
    primary: "Usar modelo principal",
    default: "Padrão",
    unavailable: "Indisponível",
    privacy: "As solicitações de título podem ir para outro provedor. Com o envio de registros ativado, a DeepSeek também pode receber eventos da sessão e dados do ambiente.",
    load_failed: "Não foi possível carregar as configurações do modelo.",
    conflict: "As configurações do modelo mudaram em outro lugar. Recarregue para ver os valores atuais.",
    partial: "Alguns modelos estão indisponíveis",
    unconfirmed: "Não foi possível confirmar a alteração. Recarregue as configurações antes de tentar novamente.",
};

pub(super) fn texts(locale: Locale) -> &'static Texts {
    match locale {
        Locale::En => &EN,
        Locale::Zh => &ZH,
        Locale::Ja => &JA,
        Locale::Es => &ES,
        Locale::Fr => &FR,
        Locale::De => &DE,
        Locale::Ru => &RU,
        Locale::Pt => &PT,
    }
}
