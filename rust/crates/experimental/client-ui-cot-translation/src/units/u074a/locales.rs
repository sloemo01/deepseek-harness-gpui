//! Locale-owned copy for reasoning translation and its preferences.
use dsh_ui_prelude::locale::Locale;
/// Dictionary namespace for this plugin.
pub const NS: &str = "cotTranslation";
/// Locale dictionary keys in English declaration order.
pub const COT_TRANSLATION_KEYS: [&str; 37] = [
    "provider",
    "google",
    "bing",
    "deepseekAccount",
    "deepseekOfficial",
    "providerUnavailableOption",
    "providerUnavailable",
    "paidNotice",
    "anonymousNotice",
    "targetLanguage",
    "targetLanguageHint",
    "privacy",
    "translation",
    "original",
    "retry",
    "failed",
    "translating",
    "invalidProvider",
    "invalidLanguage",
    "overridden",
    "reset",
    "unavailable",
    "readOnly",
    "saveFailed",
    "save",
    "saving",
    "copy",
    "copied",
    "codeTitle",
    "wrap",
    "unwrap",
    "footnotes",
    "selectedModel",
    "modelNotice",
    "modelHint",
    "modelFailed",
    "modelDisabled",
];
pub const EN: [(&str, &str); 37] = [
    ("provider", "Translation service"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("deepseekAccount", "DeepSeek Flash — account (paid)"),
    ("deepseekOfficial", "DeepSeek Flash — official API (paid)"),
    ("providerUnavailableOption", "{provider} — unavailable"),
    (
        "providerUnavailable",
        "This provider is unavailable. Configure your DeepSeek account or official API provider, or choose an available service.",
    ),
    (
        "paidNotice",
        "Each uncached fragment sends a separate paid DeepSeek Flash request through the selected account or official API credentials. Reopening reasoning reuses saved results; changing the provider, language, source text, or request settings may send a new paid request.",
    ),
    (
        "anonymousNotice",
        "Bing and Google need no translation login or API key. Their anonymous endpoints may reject or limit requests.",
    ),
    ("targetLanguage", "Target language"),
    (
        "targetLanguageHint",
        "auto follows the UI language; language codes such as zh, en, and ja also work.",
    ),
    (
        "privacy",
        "Expanded reasoning is sent to the selected service. It may contain private code or conversation details.",
    ),
    ("translation", "View translation"),
    ("original", "View original"),
    ("retry", "Retry"),
    ("failed", "Translation failed. Showing the original."),
    ("translating", "Translating reasoning"),
    ("invalidProvider", "Choose a translation service."),
    (
        "invalidLanguage",
        "Enter auto or a language code, such as zh, en, or ja.",
    ),
    ("overridden", "Overridden"),
    ("reset", "Reset to default"),
    ("unavailable", "Translation preferences are unavailable."),
    ("readOnly", "This deployment stores settings read-only."),
    (
        "saveFailed",
        "The deployment did not accept these values; they were left for you to correct.",
    ),
    ("save", "Save"),
    ("saving", "Saving…"),
    ("copy", "Copy"),
    ("copied", "Copied"),
    ("codeTitle", "Code block"),
    ("wrap", "Wrap lines"),
    ("unwrap", "Unwrap lines"),
    ("footnotes", "Footnotes"),
    ("selectedModel", "Selected model"),
    ("modelNotice", "Each uncached fragment is sent in a separate request to the translation model you choose on this page. The model provider may charge for these requests. Reopening reasoning reuses saved results when the text, languages, model and request settings match."),
    ("modelHint", "Translation model settings apply only after you choose “{selectedModel}” as the translation service and save."),
    ("modelFailed", "Model translation failed. Showing the original. Check your credentials and the translation model in cordis.patch.yml."),
    ("modelDisabled", "The model service is disabled. Choose Bing or Google, or enable the model service."),
];
pub const ZH: [(&str, &str); 37] = [
    ("provider", "翻译服务"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("deepseekAccount", "DeepSeek Flash · 账号（付费）"),
    ("deepseekOfficial", "DeepSeek Flash · 官方 API（付费）"),
    ("providerUnavailableOption", "{provider} — 不可用"),
    (
        "providerUnavailable",
        "此服务暂不可用，请配置 DeepSeek 账号或官方 API 服务，或选择可用的翻译服务",
    ),
    (
        "paidNotice",
        "每个未缓存片段都会通过所选账号或官方 API 凭据单独发送一次付费的 DeepSeek Flash 请求；重新展开会复用已保存的译文，更改服务、语言、原文或请求设置可能发送新的付费请求",
    ),
    (
        "anonymousNotice",
        "Bing 和 Google 翻译无需额外登录或 API key，但匿名接口可能拒绝或限制请求",
    ),
    ("targetLanguage", "目标语言"),
    (
        "targetLanguageHint",
        "auto 使用界面语言；也可填写语言代码，例如 zh、en、ja",
    ),
    (
        "privacy",
        "展开的思考内容会发送给所选翻译服务，可能包含私有代码或对话细节。",
    ),
    ("translation", "查看译文"),
    ("original", "查看原文"),
    ("retry", "重试"),
    ("failed", "翻译暂不可用，已显示原文"),
    ("translating", "正在翻译思考内容"),
    ("invalidProvider", "请选择翻译服务"),
    ("invalidLanguage", "请填写 auto 或语言代码，例如 zh、en、ja"),
    ("overridden", "已覆盖"),
    ("reset", "恢复默认"),
    ("unavailable", "翻译设置暂不可用"),
    ("readOnly", "本部署的设置为只读"),
    ("saveFailed", "本部署没有接受这些值，已保留供你修改"),
    ("save", "保存"),
    ("saving", "保存中…"),
    ("copy", "复制"),
    ("copied", "已复制"),
    ("codeTitle", "代码块"),
    ("wrap", "自动换行"),
    ("unwrap", "不换行"),
    ("footnotes", "脚注"),
    ("selectedModel", "所选模型"),
    ("modelNotice", "每个未缓存片段都会单独发送给本页选定的翻译模型，模型提供商可能会收费。原文、语言、模型和请求设置相同时，重新展开会复用已保存的译文"),
    ("modelHint", "将翻译服务设为“{selectedModel}”并保存后，翻译模型设置才会生效"),
    ("modelFailed", "模型翻译失败，已显示原文。请检查凭据和 cordis.patch.yml 中的翻译模型配置"),
    ("modelDisabled", "模型服务未启用。请改选 Bing 或 Google，或启用模型服务"),
];
pub const JA: [(&str, &str); 37] = [
    ("provider", "翻訳サービス"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("deepseekAccount", "DeepSeek Flash — アカウント (有料)"),
    ("deepseekOfficial", "DeepSeek Flash — 公式 API (有料)"),
    ("providerUnavailableOption", "{provider} — 利用不可"),
    (
        "providerUnavailable",
        "このプロバイダーは利用できません。DeepSeek アカウントまたは公式 API プロバイダーを設定するか、利用可能なサービスを選択してください。",
    ),
    (
        "paidNotice",
        "キャッシュされていないフラグメントごとに、選択したアカウントまたは公式 API の認証情報を通じて、個別の有料 DeepSeek Flash リクエストが送信されます。推論を再度開くと保存済みの結果が再利用されますが、プロバイダー、言語、ソーステキスト、またはリクエスト設定を変更すると、新たな有料リクエストが送信される場合があります。",
    ),
    (
        "anonymousNotice",
        "Bing と Google は翻訳のログインや API キーが不要です。これらの匿名エンドポイントはリクエストを拒否したり制限したりする場合があります。",
    ),
    ("targetLanguage", "翻訳先の言語"),
    (
        "targetLanguageHint",
        "auto は UI の言語に従います。zh、en、ja などの言語コードも使用できます。",
    ),
    (
        "privacy",
        "展開された推論は選択したサービスに送信されます。非公開のコードや会話の詳細が含まれている可能性があります。",
    ),
    ("translation", "翻訳を表示"),
    ("original", "原文を表示"),
    ("retry", "再試行"),
    ("failed", "翻訳に失敗しました。原文を表示しています。"),
    ("translating", "推論を翻訳中"),
    ("invalidProvider", "翻訳サービスを選択してください。"),
    (
        "invalidLanguage",
        "auto または zh、en、ja などの言語コードを入力してください。",
    ),
    ("overridden", "上書き済み"),
    ("reset", "デフォルトに戻す"),
    ("unavailable", "翻訳設定を利用できません。"),
    (
        "readOnly",
        "このデプロイでは設定は読み取り専用で保存されます。",
    ),
    (
        "saveFailed",
        "このデプロイでは値が受け入れられませんでした。修正のために値はそのまま残されています。",
    ),
    ("save", "保存"),
    ("saving", "保存中…"),
    ("copy", "コピー"),
    ("copied", "コピーしました"),
    ("codeTitle", "コードブロック"),
    ("wrap", "折り返し"),
    ("unwrap", "折り返しを解除"),
    ("footnotes", "脚注"),
    ("selectedModel", "選択したモデル"),
    ("modelNotice", "キャッシュにない各断片は、このページで選択した翻訳モデルに個別に送信されます。モデルの提供元から料金を請求される場合があります。原文、言語、モデル、リクエスト設定が同じ場合は保存済みの翻訳を再利用します。"),
    ("modelHint", "翻訳サービスを「{selectedModel}」に変更して保存すると、翻訳モデルの設定が適用されます。"),
    ("modelFailed", "モデルによる翻訳に失敗したため、原文を表示しています。認証情報と cordis.patch.yml の翻訳モデル設定を確認してください。"),
    ("modelDisabled", "モデルサービスが無効です。Bing か Google を選ぶか、モデルサービスを有効にしてください。"),
];
pub const ES: [(&str, &str); 37] = [
    ("provider", "Servicio de traducción"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("deepseekAccount", "DeepSeek Flash — cuenta (pago)"),
    ("deepseekOfficial", "Flash DeepSeek: API oficial (de pago)"),
    ("providerUnavailableOption", "{provider} — no disponible"),
    (
        "providerUnavailable",
        "Este proveedor no está disponible. Configura tu cuenta DeepSeek o proveedor oficial de API, o elige un servicio disponible.",
    ),
    (
        "paidNotice",
        "Cada fragmento no almacenado en caché envía una solicitud Flash DeepSeek paga por separado a través de la cuenta seleccionada o las credenciales oficiales de API. El razonamiento de reapertura reutiliza los resultados guardados; cambiar el proveedor, el idioma, el texto fuente o la configuración de la solicitud puede enviar una nueva solicitud paga.",
    ),
    (
        "anonymousNotice",
        "Bing y Google no necesitan inicio de sesión de traducción ni clave API. Sus puntos finales anónimos pueden rechazar o limitar solicitudes.",
    ),
    ("targetLanguage", "Idioma de destino"),
    (
        "targetLanguageHint",
        "auto sigue el idioma de la interfaz de usuario; Los códigos de idioma como zh, en y ja también funcionan.",
    ),
    (
        "privacy",
        "Se envía el razonamiento ampliado al servicio seleccionado. Puede contener código privado o detalles de la conversación.",
    ),
    ("translation", "Ver traducción"),
    ("original", "Ver original"),
    ("retry", "Reintentar"),
    ("failed", "La traducción falló. Mostrando el original."),
    ("translating", "Traducir razonamiento"),
    ("invalidProvider", "Elija un servicio de traducción."),
    (
        "invalidLanguage",
        "Ingrese auto o un código de idioma, como zh, en o ja.",
    ),
    ("overridden", "Anulado"),
    ("reset", "Restablecer los valores predeterminados"),
    (
        "unavailable",
        "Las preferencias de traducción no están disponibles.",
    ),
    (
        "readOnly",
        "Esta implementación almacena configuraciones de solo lectura.",
    ),
    (
        "saveFailed",
        "El despliegue no aceptó estos valores; quedaron para que usted los corrigiera.",
    ),
    ("save", "Guardar"),
    ("saving", "Guardando…"),
    ("copy", "Copiar"),
    ("copied", "Copiado"),
    ("codeTitle", "Bloque de código"),
    ("wrap", "Ajustar líneas"),
    ("unwrap", "Desenvolver líneas"),
    ("footnotes", "Notas a pie de página"),
    ("selectedModel", "Modelo seleccionado"),
    ("modelNotice", "Cada fragmento sin traducción en caché se envía por separado al modelo de traducción que elijas en esta página. El proveedor del modelo puede cobrar por estas solicitudes. Las traducciones guardadas se reutilizan si coinciden el texto, los idiomas, el modelo y los ajustes de la solicitud."),
    ("modelHint", "Los ajustes del modelo de traducción solo se aplican después de elegir «{selectedModel}» como servicio de traducción y guardar los cambios."),
    ("modelFailed", "Falló la traducción con el modelo. Se muestra el original. Revisa tus credenciales y el modelo de traducción en cordis.patch.yml."),
    ("modelDisabled", "El servicio de modelos está desactivado. Elige Bing o Google, o activa el servicio de modelos."),
];
pub const FR: [(&str, &str); 37] = [
    ("provider", "Service de traduction"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("deepseekAccount", "DeepSeek Flash — compte (payant)"),
    ("deepseekOfficial", "DeepSeek Flash — API officiel (payant)"),
    ("providerUnavailableOption", "{provider} — indisponible"),
    (
        "providerUnavailable",
        "Ce fournisseur n'est pas disponible. Configurez votre compte DeepSeek ou votre fournisseur officiel API, ou choisissez un service disponible.",
    ),
    (
        "paidNotice",
        "Chaque fragment non mis en cache envoie une demande Flash DeepSeek payante distincte via le compte sélectionné ou les informations d'identification officielles API. La réouverture du raisonnement réutilise les résultats enregistrés ; la modification du fournisseur, de la langue, du texte source ou des paramètres de la demande peut envoyer une nouvelle demande payante.",
    ),
    (
        "anonymousNotice",
        "Bing et Google n'ont pas besoin de connexion de traduction ni de clé API. Leurs points de terminaison anonymes peuvent rejeter ou limiter les demandes.",
    ),
    ("targetLanguage", "Langue cible"),
    (
        "targetLanguageHint",
        "auto suit la langue de l'interface utilisateur ; les codes de langue tels que zh, en et ja fonctionnent également.",
    ),
    (
        "privacy",
        "Le raisonnement étendu est envoyé au service sélectionné. Il peut contenir du code privé ou des détails de conversation.",
    ),
    ("translation", "Voir la traduction"),
    ("original", "Voir l'original"),
    ("retry", "Réessayer"),
    ("failed", "La traduction a échoué. Montrant l'original."),
    ("translating", "Traduire le raisonnement"),
    ("invalidProvider", "Choisissez un service de traduction."),
    (
        "invalidLanguage",
        "Saisissez auto ou un code de langue, tel que zh, en ou ja.",
    ),
    ("overridden", "Remplacé"),
    ("reset", "Réinitialiser aux valeurs par défaut"),
    (
        "unavailable",
        "Les préférences de traduction ne sont pas disponibles.",
    ),
    (
        "readOnly",
        "Ce déploiement stocke les paramètres en lecture seule.",
    ),
    (
        "saveFailed",
        "Le déploiement n'a pas accepté ces valeurs ; ils vous ont été laissés à corriger.",
    ),
    ("save", "Enregistrer"),
    ("saving", "Sauvegarde…"),
    ("copy", "Copier"),
    ("copied", "Copié"),
    ("codeTitle", "Bloc de code"),
    ("wrap", "Activer le retour à la ligne"),
    ("unwrap", "Dérouler les lignes"),
    ("footnotes", "Notes de bas de page"),
    ("selectedModel", "Modèle sélectionné"),
    ("modelNotice", "Chaque fragment sans traduction en cache est envoyé séparément au modèle de traduction choisi sur cette page. Le fournisseur du modèle peut facturer ces requêtes. Les traductions enregistrées sont réutilisées si le texte, les langues, le modèle et les paramètres de requête sont identiques."),
    ("modelHint", "Les paramètres du modèle de traduction ne s’appliquent qu’après avoir choisi « {selectedModel} » comme service de traduction et enregistré ce choix."),
    ("modelFailed", "La traduction par le modèle a échoué. Le texte original s’affiche. Vérifiez vos identifiants et le modèle de traduction dans cordis.patch.yml."),
    ("modelDisabled", "Le service de modèles est désactivé. Choisissez Bing ou Google, ou activez le service de modèles."),
];
pub const DE: [(&str, &str); 37] = [
    ("provider", "Übersetzungsdienst"),
    ("google", "Google"),
    ("bing", "Bing"),
    (
        "deepseekAccount",
        "DeepSeek Flash – Konto (kostenpflichtig)",
    ),
    (
        "deepseekOfficial",
        "DeepSeek Flash – offizieller API (kostenpflichtig)",
    ),
    ("providerUnavailableOption", "{provider} – nicht verfügbar"),
    (
        "providerUnavailable",
        "Dieser Anbieter ist nicht verfügbar. Konfigurieren Sie Ihr DeepSeek-Konto oder Ihren offiziellen API-Anbieter oder wählen Sie einen verfügbaren Dienst.",
    ),
    (
        "paidNotice",
        "Jedes nicht zwischengespeicherte Fragment sendet eine separate kostenpflichtige DeepSeek-Flash-Anfrage über das ausgewählte Konto oder die offiziellen API-Anmeldeinformationen. Beim erneuten Öffnen der Argumentation werden gespeicherte Ergebnisse wiederverwendet. Wenn Sie den Anbieter, die Sprache, den Quelltext oder die Anfrageeinstellungen ändern, wird möglicherweise eine neue kostenpflichtige Anfrage gesendet.",
    ),
    (
        "anonymousNotice",
        "Für Bing und Google ist weder ein Übersetzungs-Login noch ein API-Schlüssel erforderlich. Ihre anonymen Endpunkte können Anfragen ablehnen oder einschränken.",
    ),
    ("targetLanguage", "Zielsprache"),
    (
        "targetLanguageHint",
        "folgt automatisch der UI-Sprache; Sprachcodes wie zh, en und ja funktionieren ebenfalls.",
    ),
    (
        "privacy",
        "Die erweiterte Begründung wird an den ausgewählten Dienst gesendet. Es kann private Code- oder Konversationsdetails enthalten.",
    ),
    ("translation", "Übersetzung ansehen"),
    ("original", "Original ansehen"),
    ("retry", "Erneut versuchen"),
    (
        "failed",
        "Die Übersetzung ist fehlgeschlagen. Zeigt das Original.",
    ),
    ("translating", "Argumentation übersetzen"),
    ("invalidProvider", "Wählen Sie einen Übersetzungsdienst."),
    (
        "invalidLanguage",
        "Geben Sie auto oder einen Sprachcode ein, z. B. zh, en oder ja.",
    ),
    ("overridden", "Überschrieben"),
    ("reset", "Auf Standard zurücksetzen"),
    (
        "unavailable",
        "Übersetzungseinstellungen sind nicht verfügbar.",
    ),
    (
        "readOnly",
        "Diese Bereitstellung speichert Einstellungen schreibgeschützt.",
    ),
    (
        "saveFailed",
        "Die Bereitstellung hat diese Werte nicht akzeptiert. Sie mussten sie korrigieren.",
    ),
    ("save", "Speichern"),
    ("saving", "Speichern…"),
    ("copy", "Kopieren"),
    ("copied", "Kopiert"),
    ("codeTitle", "Codeblock"),
    ("wrap", "Zeilen umbrechen"),
    ("unwrap", "Zeilen abwickeln"),
    ("footnotes", "Fußnoten"),
    ("selectedModel", "Ausgewähltes Modell"),
    ("modelNotice", "Jeder Abschnitt ohne zwischengespeicherte Übersetzung wird einzeln an das auf dieser Seite ausgewählte Übersetzungsmodell gesendet. Der Modellanbieter kann diese Anfragen in Rechnung stellen. Bei gleichem Text, gleichen Sprachen, gleichem Modell und gleichen Anfrageeinstellungen wird die gespeicherte Übersetzung verwendet."),
    ("modelHint", "Die Einstellungen für das Übersetzungsmodell gelten erst, wenn Sie „{selectedModel}“ als Übersetzungsdienst wählen und die Auswahl speichern."),
    ("modelFailed", "Die Übersetzung mit dem Modell ist fehlgeschlagen. Der Originaltext wird angezeigt. Prüfen Sie Ihre Zugangsdaten und das Übersetzungsmodell in cordis.patch.yml."),
    ("modelDisabled", "Der Modelldienst ist deaktiviert. Wählen Sie Bing oder Google oder aktivieren Sie den Modelldienst."),
];
pub const RU: [(&str, &str); 37] = [
    ("provider", "Сервис перевода"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("deepseekAccount", "DeepSeek Flash — аккаунт (платный)"),
    (
        "deepseekOfficial",
        "DeepSeek Flash — официальный API (платный)",
    ),
    ("providerUnavailableOption", "{provider} — недоступен"),
    (
        "providerUnavailable",
        "Этот провайдер недоступен. Настройте свою учетную запись DeepSeek или официального провайдера API или выберите доступную услугу.",
    ),
    (
        "paidNotice",
        "Каждый некэшированный фрагмент отправляет отдельный платный запрос DeepSeek Flash через выбранную учетную запись или официальные учетные данные API. При повторном открытии рассуждений повторно используются сохраненные результаты; изменение провайдера, языка, исходного текста или настроек запроса может привести к отправке нового платного запроса.",
    ),
    (
        "anonymousNotice",
        "Bing и Google не требуют для перевода ни входа в аккаунт, ни ключа API. Их анонимные конечные точки могут отклонять или ограничивать запросы.",
    ),
    ("targetLanguage", "Целевой язык"),
    (
        "targetLanguageHint",
        "auto — язык интерфейса; также можно указать код языка, например zh, en или ja.",
    ),
    (
        "privacy",
        "Развернутые рассуждения отправляются в выбранный сервис. Они могут содержать закрытый код или детали диалога.",
    ),
    ("translation", "Посмотреть перевод"),
    ("original", "Посмотреть оригинал"),
    ("retry", "Повторить"),
    ("failed", "Перевод не удался. Показан оригинал."),
    ("translating", "Перевод рассуждений"),
    ("invalidProvider", "Выберите сервис перевода."),
    (
        "invalidLanguage",
        "Введите auto или код языка, например zh, en или ja.",
    ),
    ("overridden", "Переопределено"),
    ("reset", "Вернуть значение по умолчанию"),
    ("unavailable", "Настройки перевода недоступны."),
    (
        "readOnly",
        "В этом развертывании настройки доступны только для чтения.",
    ),
    (
        "saveFailed",
        "Развертывание не приняло эти значения; они оставлены для исправления.",
    ),
    ("save", "Сохранить"),
    ("saving", "Сохранение…"),
    ("copy", "Копировать"),
    ("copied", "Скопировано"),
    ("codeTitle", "Блок кода"),
    ("wrap", "Переносить строки"),
    ("unwrap", "Не переносить строки"),
    ("footnotes", "Сноски"),
    ("selectedModel", "Выбранная модель"),
    ("modelNotice", "Каждый некэшированный фрагмент отправляется отдельно модели перевода, выбранной на этой странице, и провайдер может взимать за это плату. При повторном открытии рассуждений используется сохраненный перевод, если исходный текст, языки, модель и настройки запроса совпадают."),
    ("modelHint", "Настройки модели перевода применяются только после того, как вы выберете «{selectedModel}» в качестве сервиса перевода и сохраните изменения."),
    ("modelFailed", "Не удалось перевести текст с помощью модели. Показан оригинал. Проверьте учётные данные и модель перевода в cordis.patch.yml."),
    ("modelDisabled", "Сервис моделей отключён. Выберите Bing или Google либо включите сервис моделей."),
];
pub const PT: [(&str, &str); 37] = [
    ("provider", "Serviço de tradução"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("deepseekAccount", "DeepSeek Flash — conta (paga)"),
    ("deepseekOfficial", "DeepSeek Flash — oficial API (pago)"),
    ("providerUnavailableOption", "{provider} — indisponível"),
    (
        "providerUnavailable",
        "Este provedor não está disponível. Configure sua conta DeepSeek ou provedor API oficial ou escolha um serviço disponível.",
    ),
    (
        "paidNotice",
        "Cada fragmento não armazenado em cache envia uma solicitação Flash DeepSeek paga separada por meio da conta selecionada ou das credenciais API oficiais. A reabertura do raciocínio reutiliza resultados salvos; alterar o provedor, o idioma, o texto fonte ou as configurações da solicitação pode enviar uma nova solicitação paga.",
    ),
    (
        "anonymousNotice",
        "O Bing e o Google não precisam de login de tradução ou chave API. Seus endpoints anônimos podem rejeitar ou limitar solicitações.",
    ),
    ("targetLanguage", "Idioma alvo"),
    (
        "targetLanguageHint",
        "auto segue o idioma da UI; códigos de idioma como zh, en e ja também funcionam.",
    ),
    (
        "privacy",
        "O raciocínio expandido é enviado ao serviço selecionado. Pode conter código privado ou detalhes da conversa.",
    ),
    ("translation", "Ver tradução"),
    ("original", "Ver original"),
    ("retry", "Tentar novamente"),
    ("failed", "A tradução falhou. Mostrando o original."),
    ("translating", "Traduzindo o raciocínio"),
    ("invalidProvider", "Escolha um serviço de tradução."),
    (
        "invalidLanguage",
        "Insira auto ou um código de idioma, como zh, en ou ja.",
    ),
    ("overridden", "Substituído"),
    ("reset", "Redefinir para o padrão"),
    (
        "unavailable",
        "As preferências de tradução não estão disponíveis.",
    ),
    (
        "readOnly",
        "Esta implantação armazena configurações somente leitura.",
    ),
    (
        "saveFailed",
        "A implantação não aceitou esses valores; eles foram deixados para você corrigir.",
    ),
    ("save", "Salvar"),
    ("saving", "Salvando…"),
    ("copy", "Copiar"),
    ("copied", "Copiado"),
    ("codeTitle", "Bloco de código"),
    ("wrap", "Quebrar linhas"),
    ("unwrap", "Desembrulhar linhas"),
    ("footnotes", "Notas de rodapé"),
    ("selectedModel", "Modelo selecionado"),
    ("modelNotice", "Cada fragmento sem tradução em cache é enviado separadamente ao modelo de tradução escolhido nesta página. O provedor do modelo pode cobrar por essas solicitações. As traduções salvas são reutilizadas se o texto, os idiomas, o modelo e as configurações da solicitação coincidirem."),
    ("modelHint", "As configurações do modelo de tradução só se aplicam depois que você escolhe “{selectedModel}” como serviço de tradução e salva as alterações."),
    ("modelFailed", "A tradução pelo modelo falhou. O original está sendo exibido. Verifique suas credenciais e o modelo de tradução em cordis.patch.yml."),
    ("modelDisabled", "O serviço de modelos está desativado. Escolha Bing ou Google ou ative o serviço de modelos."),
];

fn table(locale: Locale) -> &'static [(&'static str, &'static str)] {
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

/// Exact plugin dictionary lookup. Unknown keys follow locale-runtime behavior
/// and render as the key itself.
pub fn lookup<'a>(locale: Locale, key: &'a str) -> &'a str {
    table(locale)
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
        .unwrap_or(key)
}

/// Substitute `{name}` placeholders in one non-rescanning pass, matching the
/// client locale runtime's substitution behavior for this dictionary.
pub fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut copied = 0usize;
    let bytes = template.as_bytes();
    let mut at = 0usize;
    while at < bytes.len() {
        if bytes[at] != b'{' {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
            end += 1;
        }
        if end == at + 1 || end >= bytes.len() || bytes[end] != b'}' {
            at += 1;
            continue;
        }
        let name = &template[at + 1..end];
        out.push_str(&template[copied..at]);
        match args.iter().find(|(arg, _)| *arg == name) {
            Some((_, value)) => out.push_str(value),
            None => out.push_str(&template[at..=end]),
        }
        at = end + 1;
        copied = at;
    }
    out.push_str(&template[copied..]);
    out
}

/// Shared form chrome labels projected from the active plugin dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CotTranslationFormLabels {
    pub unavailable: &'static str,
    pub read_only: &'static str,
    pub save_failed: &'static str,
    pub save: &'static str,
    pub saving: &'static str,
}

pub fn form_labels(locale: Locale) -> CotTranslationFormLabels {
    CotTranslationFormLabels {
        unavailable: lookup(locale, "unavailable"),
        read_only: lookup(locale, "readOnly"),
        save_failed: lookup(locale, "saveFailed"),
        save: lookup(locale, "save"),
        saving: lookup(locale, "saving"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionaries_cover_the_same_keys_in_order() {
        for table in [&EN, &ZH, &JA, &ES, &FR, &DE, &RU, &PT] {
            assert_eq!(
                table.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
                COT_TRANSLATION_KEYS
            );
        }
    }

    #[test]
    fn pinned_copy_and_interpolation_are_exact() {
        assert_eq!(lookup(Locale::En, "translation"), "View translation");
        assert_eq!(lookup(Locale::Zh, "retry"), "重试");
        assert_eq!(lookup(Locale::Pt, "bing"), "Bing");
        assert_eq!(
            interpolate(
                lookup(Locale::En, "providerUnavailableOption"),
                &[("provider", "Bing")]
            ),
            "Bing — unavailable"
        );
    }
}
