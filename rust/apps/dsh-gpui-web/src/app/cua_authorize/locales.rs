//! Copy for the Computer Use permission section: the oracle `cuaPermissions`
//! dictionary (`packages/experimental/cua/src/client/locales.ts`) in all eight
//! shipped locales.
//!
//! The browser registers the namespace into the client locale service. The
//! native shell carries the same keys here because the catalog generated under
//! `ui-core` holds only the namespaces the native client renders, and the oracle
//! extraction is the authority for this one. Values are transcriptions, except
//! where DSH differs: the engine row, the toast after a permission request, and
//! the Revoke button, and no paragraph recommending the oracle's program mode. `get` falls
//! back to English exactly as the Client locale chain does.

use dsh_ui_prelude::Locale;

/// Oracle namespace of the permission section.
#[allow(dead_code)] // the transcribed namespace id; lookups go through the key constants
pub const NAMESPACE: &str = "cuaPermissions";

/// Copy keys this section reads, grouped by the row that renders them.
#[allow(dead_code)]
pub mod keys {
    pub const COMPUTER_USE: &str = "computerUse";
    pub const COMPUTER_USE_DESCRIPTION: &str = "computerUseDescription";
    pub const ENABLE_COMPUTER_USE: &str = "enableComputerUse";
    pub const INPUT_NOT_SAVED: &str = "inputNotSaved";

    /// What an application of the Session panel does.
    pub const APPS_ACTIVE: &str = "apps.active";
    pub const APPS_IDLE: &str = "apps.idle";
    pub const APPS_FINISHED: &str = "apps.finished";

    pub const TITLE: &str = "title";
    pub const INTRO: &str = "intro";
    pub const INTRO_CAUTION: &str = "introCaution";
    pub const SYSTEM_PERMISSIONS: &str = "systemPermissions";
    pub const PERMISSIONS_INTRO: &str = "permissionsIntro";
    pub const PREFERENCES_TITLE: &str = "preferencesTitle";
    pub const SHOW_PREVIEW_TITLE: &str = "showPreviewTitle";
    pub const SHOW_PREVIEW_BODY: &str = "showPreviewBody";
    pub const ACCESSIBILITY_PERMISSION: &str = "accessibilityPermission";
    pub const SCREEN_RECORDING_PERMISSION: &str = "screenRecordingPermission";
    pub const APPLICATIONS_TITLE: &str = "applicationsTitle";
    pub const ENGINE_TITLE: &str = "engineTitle";
    pub const ENGINE_BODY: &str = "engineBody";

    pub const ACCESSIBILITY: &str = "accessibility";
    pub const SCREEN_RECORDING: &str = "screenRecording";
    pub const ACCESSIBILITY_USE: &str = "accessibilityUse";
    pub const SCREEN_RECORDING_USE: &str = "screenRecordingUse";
    pub const DRAG: &str = "drag";
    pub const DRAG_ABOVE: &str = "dragAbove";
    pub const PERMISSION_HINT: &str = "permissionHint";

    pub const GRANTED: &str = "granted";
    pub const UNKNOWN: &str = "unknown";
    pub const REQUEST: &str = "request";
    pub const SETTINGS: &str = "settings";
    pub const RETRY: &str = "retry";

    pub const ALLOWED_APPS: &str = "allowedApps";
    pub const BLOCKED_APPS: &str = "blockedApps";
    pub const NO_APPS: &str = "noApps";
    pub const REVOKE: &str = "revoke";
    pub const REVOKED: &str = "revoked";
    pub const REQUESTED: &str = "requested";
    pub const OPENED: &str = "opened";

    pub const APPLICATIONS_FAILED: &str = "applicationsFailed";
    pub const ICONS_FAILED: &str = "iconsFailed";
    pub const FAILED: &str = "failed";
    pub const QUERY_FAILED: &str = "queryFailed";
    pub const PROVIDER_LOOKUP_FAILED: &str = "providerLookupFailed";
    pub const WINDOWS_HELPER_BUILD: &str = "windowsHelperBuild";
    pub const WINDOWS_HELPER_PATH: &str = "windowsHelperPath";

    pub const WINDOWS_DESKTOP: &str = "windowsDesktop";
    pub const WINDOWS_DESKTOP_USE: &str = "windowsDesktopUse";
    pub const WINDOWS_CAPTURE: &str = "windowsCapture";
    pub const AVAILABLE: &str = "available";
    pub const UNAVAILABLE: &str = "unavailable";
    pub const LOCKED: &str = "locked";
    pub const ELEVATED: &str = "elevated";
    pub const STANDARD_PRIVILEGES: &str = "standardPrivileges";
    pub const WINDOWS_INSTRUCTIONS: &str = "windowsInstructions";

    pub const SETUP_TITLE: &str = "setupTitle";
    pub const SETUP_BODY: &str = "setupBody";
    pub const SETUP_QUERY_FAILED: &str = "setupQueryFailed";
    pub const WINDOWS_SETUP_TITLE: &str = "windowsSetupTitle";
    pub const WINDOWS_SETUP_BODY: &str = "windowsSetupBody";
    pub const WINDOWS_SESSION_UNKNOWN: &str = "windowsSessionUnknown";
    pub const WINDOWS_CAPTURE_UNAVAILABLE: &str = "windowsCaptureUnavailable";
    pub const OPEN_SETUP: &str = "openSetup";
    pub const LATER: &str = "later";
    pub const CLOSE: &str = "close";
    pub const APPLICATION_INTERACTION: &str = "applicationInteraction";

    pub const APPROVAL_RISKS: &str = "approvalRisks";
    pub const APPROVAL_RISK_TITLE: &str = "approvalRiskTitle";
    pub const APPROVAL_RISK_NOTICE: &str = "approvalRiskNotice";

    pub const FIRST_USE_TITLE: &str = "firstUse.title";
    pub const FIRST_USE_LEAD: &str = "firstUse.lead";
    pub const FIRST_USE_MACOS_PERMISSIONS: &str = "firstUse.macosPermissions";
    pub const FIRST_USE_APPROVAL_LABEL: &str = "firstUse.approvalLabel";
    pub const FIRST_USE_APPROVAL_BODY: &str = "firstUse.approvalBody";
    pub const FIRST_USE_BACKGROUND_LABEL: &str = "firstUse.backgroundLabel";
    pub const FIRST_USE_BACKGROUND_BODY: &str = "firstUse.backgroundBody";
    pub const FIRST_USE_STOP_LABEL: &str = "firstUse.stopLabel";
    pub const FIRST_USE_STOP_BODY: &str = "firstUse.stopBody";
    pub const FIRST_USE_SETTINGS_HINT: &str = "firstUse.settingsHint";
    pub const FIRST_USE_OPEN_SETTINGS: &str = "firstUse.openSettings";
    pub const FIRST_USE_ACKNOWLEDGE: &str = "firstUse.acknowledge";
    pub const FIRST_USE_ACKNOWLEDGE_COUNTDOWN: &str = "firstUse.acknowledgeCountdown";
}

/// One message in the active locale, English when the locale has no entry.
pub fn get(locale: Locale, key: &'static str) -> &'static str {
    [locale.code(), "en"]
        .iter()
        .find_map(|language| {
            TABLE
                .iter()
                .find(|(row_language, row_key, _)| row_language == language && *row_key == key)
                .map(|(_, _, message)| *message)
        })
        .unwrap_or(key)
}

/// One message with every named placeholder `args` supplies replaced; unknown
/// placeholders stay literal, matching the Client formatter.
pub fn get_with(locale: Locale, key: &'static str, args: &[(&str, &str)]) -> String {
    let mut text = get(locale, key).to_owned();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// Every message of every shipped locale.
const TABLE: &[(&str, &str, &str)] = &[
    ("en", "computerUse", r#"Computer use"#),
    ("en", "computerUseDescription", r#"Allow the agent to directly control applications on your computer."#),
    ("en", "enableComputerUse", r#"Enable computer use"#),
    ("en", "inputNotSaved", r#"The setting was not saved. Try again."#),
    ("en", "apps.active", r#"Active"#),
    ("en", "apps.idle", r#"Idle"#),
    ("en", "apps.finished", r#"Finished"#),
    ("zh", "computerUse", r#"自动电脑操作"#),
    ("zh", "computerUseDescription", r#"允许智能体直接操作电脑上的应用程序。"#),
    ("zh", "enableComputerUse", r#"启用自动电脑操作"#),
    ("zh", "inputNotSaved", r#"设置未保存，请重试"#),
    ("zh", "apps.active", r#"操作中"#),
    ("zh", "apps.idle", r#"空闲"#),
    ("zh", "apps.finished", r#"已结束"#),
    ("ja", "computerUse", r#"Computer Use"#),
    ("ja", "computerUseDescription", r#"エージェントがパソコン上のアプリを直接操作できるようにします。"#),
    ("ja", "enableComputerUse", r#"コンピューター操作を有効にする"#),
    ("ja", "inputNotSaved", r#"設定を保存できませんでした。もう一度お試しください。"#),
    ("ja", "apps.active", r#"操作中"#),
    ("ja", "apps.idle", r#"待機中"#),
    ("ja", "apps.finished", r#"終了"#),
    ("es", "computerUse", r#"Uso de la computadora"#),
    ("es", "computerUseDescription", r#"Permite que el agente controle directamente las aplicaciones de tu equipo."#),
    ("es", "enableComputerUse", r#"Activar el uso del ordenador"#),
    ("es", "inputNotSaved", r#"No se guardó la configuración. Inténtalo de nuevo."#),
    ("es", "apps.active", r#"Activo"#),
    ("es", "apps.idle", r#"Inactivo"#),
    ("es", "apps.finished", r#"Finalizado"#),
    ("fr", "computerUse", r#"Utilisation de l'ordinateur"#),
    ("fr", "computerUseDescription", r#"Permet à l’agent de contrôler directement les applications de votre ordinateur."#),
    ("fr", "enableComputerUse", r#"Activer le contrôle de l’ordinateur"#),
    ("fr", "inputNotSaved", r#"Le réglage n’a pas été enregistré. Réessayez."#),
    ("fr", "apps.active", r#"Actif"#),
    ("fr", "apps.idle", r#"Inactif"#),
    ("fr", "apps.finished", r#"Terminé"#),
    ("de", "computerUse", r#"Computernutzung"#),
    ("de", "computerUseDescription", r#"Erlaubt dem Agenten, Anwendungen auf Ihrem Computer direkt zu bedienen."#),
    ("de", "enableComputerUse", r#"Computersteuerung aktivieren"#),
    ("de", "inputNotSaved", r#"Die Einstellung wurde nicht gespeichert. Bitte erneut versuchen."#),
    ("de", "apps.active", r#"Aktiv"#),
    ("de", "apps.idle", r#"Inaktiv"#),
    ("de", "apps.finished", r#"Beendet"#),
    ("ru", "computerUse", r#"Computer Use"#),
    ("ru", "computerUseDescription", r#"Позволяет агенту напрямую управлять приложениями на вашем компьютере."#),
    ("ru", "enableComputerUse", r#"Включить Computer Use"#),
    ("ru", "inputNotSaved", r#"Настройка не сохранена. Попробуйте ещё раз."#),
    ("ru", "apps.active", r#"Активно"#),
    ("ru", "apps.idle", r#"Неактивно"#),
    ("ru", "apps.finished", r#"Завершено"#),
    ("pt", "computerUse", r#"Uso do computador"#),
    ("pt", "computerUseDescription", r#"Permite que o agente controle diretamente os aplicativos do seu computador."#),
    ("pt", "enableComputerUse", r#"Ativar o uso do computador"#),
    ("pt", "inputNotSaved", r#"A configuração não foi salva. Tente novamente."#),
    ("pt", "apps.active", r#"Ativo"#),
    ("pt", "apps.idle", r#"Inativo"#),
    ("pt", "apps.finished", r#"Concluído"#),
    ("en", "title", r#"Authorize computer use"#),
    ("en", "intro", r#"Automate actions in apps you choose, often in the background without bringing them to the foreground."#),
    ("en", "introCaution", r#"Make sure the app allows automation, and use caution."#),
    ("en", "systemPermissions", r#"System permissions"#),
    ("en", "permissionsIntro", r#"Computer use requires the following system permissions to run:"#),
    ("en", "preferencesTitle", r#"Preferences"#),
    ("en", "showPreviewTitle", r#"Show live previews"#),
    ("en", "showPreviewBody", r#"Show live previews of automated app windows inside DeepSeek Harness."#),
    ("en", "accessibilityPermission", r#"Allow {application} to read interface content, click, and type."#),
    ("en", "screenRecordingPermission", r#"Allow {application} to capture the selected application window."#),
    ("en", "applicationsTitle", r#"Saved application permissions"#),
    ("en", "engineTitle", r#"Engine"#),
    ("en", "engineBody", r#"Reads and operates applications on this Mac. It runs only while a task uses it."#),
    ("en", "accessibility", r#"Accessibility"#),
    ("en", "screenRecording", r#"Screen Recording"#),
    ("en", "accessibilityUse", r#"Read interface controls, click, and type."#),
    ("en", "screenRecordingUse", r#"Capture the selected application window."#),
    ("en", "drag", r#"Drag {application} into System Settings, or turn on its switch there."#),
    ("en", "dragAbove", r#"Drag {application} into the list above"#),
    ("en", "permissionHint", r#"Manage Accessibility and Screen Recording permissions in System Settings."#),
    ("en", "granted", r#"Allowed"#),
    ("en", "unknown", r#"Unknown"#),
    ("en", "request", r#"Request permission"#),
    ("en", "settings", r#"Open System Settings"#),
    ("en", "retry", r#"Retry"#),
    ("en", "allowedApps", r#"Always allow"#),
    ("en", "blockedApps", r#"Always deny"#),
    ("en", "noApps", r#"No always-allowed or blocked applications."#),
    ("en", "revoke", r#"Revoke"#),
    ("en", "revoked", r#"Saved permission removed; future requests will ask again"#),
    ("en", "requested", r#"System Settings opened. Drag DSH into the list, or turn on its switch."#),
    ("en", "opened", r#"System Settings opened"#),
    ("en", "applicationsFailed", r#"Could not load application access: {message}"#),
    ("en", "iconsFailed", r#"Could not load application icons: {message}"#),
    ("en", "failed", r#"Could not update permissions: {message}"#),
    ("en", "queryFailed", r#"Could not check permissions: {message}"#),
    ("en", "providerLookupFailed", r#"Could not identify the computer use provider: {message}"#),
    ("en", "windowsHelperBuild", r#"If you installed DSH through npm, build the Windows helper from the matching DSH source. In {directory}, run {x64} or {arm64} with the .NET 10 SDK for your architecture."#),
    ("en", "windowsHelperPath", r#"In the active profile’s {patch}, find or add the entry with ID {entry}. Set {path} under its {config} to the absolute path of {exe}."#),
    ("en", "windowsDesktop", r#"Interactive desktop"#),
    ("en", "windowsDesktopUse", r#"An unlocked desktop is required for observation and input."#),
    ("en", "windowsCapture", r#"Window capture"#),
    ("en", "available", r#"Available"#),
    ("en", "unavailable", r#"Unavailable"#),
    ("en", "locked", r#"Locked or disconnected"#),
    ("en", "elevated", r#"The native component is running with administrator privileges."#),
    ("en", "standardPrivileges", r#"The native component is running with standard user privileges."#),
    ("en", "windowsInstructions", r#"Keep the Windows desktop unlocked. Some input needs the target application in front. Applications running with higher privileges can refuse access."#),

    ("zh", "title", r#"给 Computer Use 授权"#),
    ("zh", "intro", r#"自动化操作你选定的应用程序，且大多数情况下无需将应用切到前台。"#),
    ("zh", "introCaution", r#"请确保目标应用允许自动化操作，并注意操作风险。"#),
    ("zh", "systemPermissions", r#"系统权限"#),
    ("zh", "permissionsIntro", r#"自动电脑操作需要以下两项系统权限才能运行："#),
    ("zh", "preferencesTitle", r#"偏好设置"#),
    ("zh", "showPreviewTitle", r#"显示实时预览"#),
    ("zh", "showPreviewBody", r#"智能体自动化操作应用时，在 DeepSeek Harness 中显示窗口实时预览。"#),
    ("zh", "accessibilityPermission", r#"允许 {application} 读取界面内容，并执行点击和键盘输入。"#),
    ("zh", "screenRecordingPermission", r#"允许 {application} 截取所选应用窗口的画面。"#),
    ("zh", "applicationsTitle", r#"已保存的应用权限"#),
    ("zh", "engineTitle", r#"引擎"#),
    ("zh", "engineBody", r#"读取并操作这台 Mac 上的应用，仅在任务使用时运行。"#),
    ("zh", "accessibility", r#"辅助功能"#),
    ("zh", "screenRecording", r#"屏幕录制"#),
    ("zh", "accessibilityUse", r#"读取界面控件、点击和输入文字"#),
    ("zh", "screenRecordingUse", r#"截取所选应用的窗口"#),
    ("zh", "drag", r#"将 {application} 拖入系统设置的列表，或在列表中打开它的开关。"#),
    ("zh", "dragAbove", r#"将 {application} 拖入上方的列表"#),
    ("zh", "permissionHint", r#"在系统设置中管理辅助功能和屏幕录制权限"#),
    ("zh", "granted", r#"已允许"#),
    ("zh", "unknown", r#"未确认"#),
    ("zh", "request", r#"申请权限"#),
    ("zh", "settings", r#"打开系统设置"#),
    ("zh", "retry", r#"重试"#),
    ("zh", "allowedApps", r#"始终允许"#),
    ("zh", "blockedApps", r#"始终拒绝"#),
    ("zh", "noApps", r#"暂无始终允许或不允许访问的应用。"#),
    ("zh", "revoke", r#"撤销"#),
    ("zh", "revoked", r#"已移除已保存的权限，后续请求将再次询问"#),
    ("zh", "requested", r#"已打开系统设置。将 DSH 拖入列表，或打开它的开关。"#),
    ("zh", "opened", r#"已打开系统设置"#),
    ("zh", "applicationsFailed", r#"无法读取应用授权：{message}"#),
    ("zh", "iconsFailed", r#"无法读取应用图标：{message}"#),
    ("zh", "failed", r#"无法更新权限：{message}"#),
    ("zh", "queryFailed", r#"无法检测权限：{message}"#),
    ("zh", "providerLookupFailed", r#"无法识别 Computer Use 提供方：{message}"#),
    ("zh", "windowsHelperBuild", r#"通过 npm 安装 DSH 后，请使用对应版本的 DSH 源码构建 Windows 辅助程序。在 {directory} 中使用 .NET 10 SDK，按电脑架构运行 {x64} 或 {arm64}。"#),
    ("zh", "windowsHelperPath", r#"在当前 profile 的 {patch} 中，找到或添加 ID 为 {entry} 的条目，将其 {config} 下的 {path} 设为 {exe} 的绝对路径。"#),
    ("zh", "windowsDesktop", r#"交互桌面"#),
    ("zh", "windowsDesktopUse", r#"观察和输入需要已解锁的桌面。"#),
    ("zh", "windowsCapture", r#"窗口截图"#),
    ("zh", "available", r#"可用"#),
    ("zh", "unavailable", r#"不可用"#),
    ("zh", "locked", r#"已锁定或断开连接"#),
    ("zh", "elevated", r#"本机组件正以管理员权限运行。"#),
    ("zh", "standardPrivileges", r#"本机组件正以普通用户权限运行。"#),
    ("zh", "windowsInstructions", r#"请保持 Windows 桌面解锁。部分输入需要将目标应用切到前台，运行权限更高的应用可能拒绝访问。"#),

    ("ja", "title", r#"コンピュータ操作を承認"#),
    ("ja", "intro", r#"あなたが選択したアプリを自動操作します。多くの場合、アプリを最前面に表示せずバックグラウンドで実行できます。"#),
    ("ja", "introCaution", r#"対象アプリが自動操作を許可していることを確認のうえ、慎重に使用してください。"#),
    ("ja", "systemPermissions", r#"システム権限"#),
    ("ja", "permissionsIntro", r#"Computer Use を実行するには、次の 2 つのシステム権限が必要です。"#),
    ("ja", "preferencesTitle", r#"環境設定"#),
    ("ja", "showPreviewTitle", r#"ライブプレビューを表示"#),
    ("ja", "showPreviewBody", r#"自動操作中のアプリウィンドウのライブプレビューを DeepSeek Harness 内に表示します。"#),
    ("ja", "accessibilityPermission", r#"{application} に画面内容の読み取り、クリック、キーボード入力を許可します。"#),
    ("ja", "screenRecordingPermission", r#"{application} に選択したアプリウィンドウの画面キャプチャを許可します。"#),
    ("ja", "applicationsTitle", r#"保存済みのアプリ権限"#),
    ("ja", "engineTitle", r#"エンジン"#),
    ("ja", "engineBody", r#"この Mac のアプリを読み取り、操作します。タスクが使用している間だけ動作します。"#),
    ("ja", "accessibility", r#"アクセシビリティ"#),
    ("ja", "screenRecording", r#"画面収録"#),
    ("ja", "accessibilityUse", r#"インターフェースのコントロールを読み取り、クリックし、入力します。"#),
    ("ja", "screenRecordingUse", r#"選択したアプリケーションのウィンドウをキャプチャします。"#),
    ("ja", "drag", r#"{application} をシステム設定の一覧にドラッグするか、一覧のスイッチをオンにしてください。"#),
    ("ja", "dragAbove", r#"{application} を上の一覧にドラッグしてください"#),
    ("ja", "permissionHint", r#"システム設定でアクセシビリティと画面収録の権限を管理してください。"#),
    ("ja", "granted", r#"許可済み"#),
    ("ja", "unknown", r#"不明"#),
    ("ja", "request", r#"権限をリクエスト"#),
    ("ja", "settings", r#"システム設定を開く"#),
    ("ja", "retry", r#"再試行"#),
    ("ja", "allowedApps", r#"常に許可"#),
    ("ja", "blockedApps", r#"常に拒否"#),
    ("ja", "noApps", r#"常に許可またはブロックされたアプリケーションはありません。"#),
    ("ja", "revoke", r#"取り消し"#),
    ("ja", "revoked", r#"保存済みの権限を削除しました。次回からは再度確認します"#),
    ("ja", "requested", r#"システム設定を開きました。DSH を一覧にドラッグするか、スイッチをオンにしてください。"#),
    ("ja", "opened", r#"システム設定を開きました"#),
    ("ja", "applicationsFailed", r#"アプリケーションのアクセスを読み込めませんでした: {message}"#),
    ("ja", "iconsFailed", r#"アプリケーションのアイコンを読み込めませんでした: {message}"#),
    ("ja", "failed", r#"権限を更新できませんでした: {message}"#),
    ("ja", "queryFailed", r#"権限を確認できませんでした: {message}"#),
    ("ja", "providerLookupFailed", r#"Computer Use のプロバイダーを特定できませんでした：{message}"#),
    ("ja", "windowsHelperBuild", r#"npm で DSH をインストールした場合は、同じバージョンの DSH のソースから Windows 用ヘルパーをビルドしてください。{directory} で .NET 10 SDK を使い、アーキテクチャに応じて {x64} または {arm64} を実行します。"#),
    ("ja", "windowsHelperPath", r#"使用中のプロファイルの {patch} で、ID が {entry} の項目を探すか追加し、その {config} 内の {path} に {exe} の絶対パスを指定してください。"#),
    ("ja", "windowsDesktop", r#"操作可能なデスクトップ"#),
    ("ja", "windowsDesktopUse", r#"画面の確認と入力にはロック解除済みのデスクトップが必要です。"#),
    ("ja", "windowsCapture", r#"ウィンドウキャプチャ"#),
    ("ja", "available", r#"利用可能"#),
    ("ja", "unavailable", r#"利用不可"#),
    ("ja", "locked", r#"ロック中または切断済み"#),
    ("ja", "elevated", r#"ネイティブコンポーネントは管理者権限で実行中です。"#),
    ("ja", "standardPrivileges", r#"ネイティブコンポーネントは標準ユーザー権限で実行中です。"#),
    ("ja", "windowsInstructions", r#"Windows デスクトップのロックを解除しておいてください。一部の入力では対象アプリを最前面にする必要があります。高い権限で実行中のアプリはアクセスを拒否する場合があります。"#),

    ("es", "title", r#"Autorizar el uso de la computadora"#),
    ("es", "intro", r#"Automatiza acciones en las aplicaciones que elijas, a menudo en segundo plano sin traerlas al primer plano."#),
    ("es", "introCaution", r#"Asegúrate de que la aplicación permita la automatización y actúa con precaución."#),
    ("es", "systemPermissions", r#"Permisos del sistema"#),
    ("es", "permissionsIntro", r#"Computer Use necesita los siguientes permisos del sistema para funcionar:"#),
    ("es", "preferencesTitle", r#"Preferencias"#),
    ("es", "showPreviewTitle", r#"Mostrar vistas previas en vivo"#),
    ("es", "showPreviewBody", r#"Muestra vistas previas en vivo de las ventanas automatizadas dentro de DeepSeek Harness."#),
    ("es", "accessibilityPermission", r#"Permite que {application} lea el contenido de la interfaz, haga clic y escriba."#),
    ("es", "screenRecordingPermission", r#"Permite que {application} capture la ventana de la aplicación seleccionada."#),
    ("es", "applicationsTitle", r#"Permisos de aplicaciones guardados"#),
    ("es", "engineTitle", r#"Motor"#),
    ("es", "engineBody", r#"Lee y controla aplicaciones en este Mac. Solo se ejecuta mientras una tarea lo usa."#),
    ("es", "accessibility", r#"Accesibilidad"#),
    ("es", "screenRecording", r#"Grabación de pantalla"#),
    ("es", "accessibilityUse", r#"Lea los controles de la interfaz, haga clic y escriba."#),
    ("es", "screenRecordingUse", r#"Capture la ventana de la aplicación seleccionada."#),
    ("es", "drag", r#"Arrastre {application} a la lista de Configuración del sistema o active allí su interruptor."#),
    ("es", "dragAbove", r#"Arrastre {application} a la lista de arriba"#),
    ("es", "permissionHint", r#"Administre los permisos de accesibilidad y grabación de pantalla en Configuración del sistema."#),
    ("es", "granted", r#"Permitido"#),
    ("es", "unknown", r#"Desconocido"#),
    ("es", "request", r#"Solicitar permiso"#),
    ("es", "settings", r#"Abrir configuración del sistema"#),
    ("es", "retry", r#"Reintentar"#),
    ("es", "allowedApps", r#"Permitir siempre"#),
    ("es", "blockedApps", r#"Denegar siempre"#),
    ("es", "noApps", r#"No hay aplicaciones siempre permitidas o bloqueadas."#),
    ("es", "revoke", r#"Revocar"#),
    ("es", "revoked", r#"Permiso guardado eliminado; las próximas solicitudes volverán a preguntar"#),
    ("es", "requested", r#"Configuración del sistema abierta. Arrastre DSH a la lista o active su interruptor."#),
    ("es", "opened", r#"Configuración del sistema abierta"#),
    ("es", "applicationsFailed", r#"No se pudo cargar el acceso a la aplicación: {message}"#),
    ("es", "iconsFailed", r#"No se pudieron cargar los íconos de la aplicación: {message}"#),
    ("es", "failed", r#"No se pudieron actualizar los permisos: {message}"#),
    ("es", "queryFailed", r#"No se pudieron verificar los permisos: {message}"#),
    ("es", "providerLookupFailed", r#"No se pudo identificar el proveedor de Computer Use: {message}"#),
    ("es", "windowsHelperBuild", r#"Si instalaste DSH con npm, compila el programa auxiliar de Windows desde las fuentes de la misma versión de DSH. En {directory}, usa el SDK de .NET 10 y ejecuta {x64} o {arm64} según la arquitectura del equipo."#),
    ("es", "windowsHelperPath", r#"En el archivo {patch} del perfil activo, busca o añade la entrada con el ID {entry}. En su sección {config}, establece {path} en la ruta absoluta de {exe}."#),
    ("es", "windowsDesktop", r#"Escritorio interactivo"#),
    ("es", "windowsDesktopUse", r#"La observación y la entrada requieren un escritorio desbloqueado."#),
    ("es", "windowsCapture", r#"Captura de ventanas"#),
    ("es", "available", r#"Disponible"#),
    ("es", "unavailable", r#"No disponible"#),
    ("es", "locked", r#"Bloqueado o desconectado"#),
    ("es", "elevated", r#"El componente nativo se ejecuta con privilegios de administrador."#),
    ("es", "standardPrivileges", r#"El componente nativo se ejecuta con privilegios de usuario estándar."#),
    ("es", "windowsInstructions", r#"Mantén desbloqueado el escritorio de Windows. Algunas entradas requieren que la aplicación esté en primer plano. Las aplicaciones con más privilegios pueden denegar el acceso."#),

    ("fr", "title", r#"Autoriser l'utilisation de l'ordinateur"#),
    ("fr", "intro", r#"Automatisez des actions dans les applications que vous choisissez, souvent en arrière-plan sans les mettre au premier plan."#),
    ("fr", "introCaution", r#"Assurez-vous que l’application autorise l’automatisation et restez prudent."#),
    ("fr", "systemPermissions", r#"Autorisations système"#),
    ("fr", "permissionsIntro", r#"Computer Use a besoin des autorisations système suivantes pour fonctionner :"#),
    ("fr", "preferencesTitle", r#"Préférences"#),
    ("fr", "showPreviewTitle", r#"Afficher les aperçus en direct"#),
    ("fr", "showPreviewBody", r#"Affiche un aperçu en direct des fenêtres d’applications automatisées dans DeepSeek Harness."#),
    ("fr", "accessibilityPermission", r#"Autorisez {application} à lire le contenu de l’interface, cliquer et saisir au clavier."#),
    ("fr", "screenRecordingPermission", r#"Autorisez {application} à capturer la fenêtre de l’application sélectionnée."#),
    ("fr", "applicationsTitle", r#"Autorisations d’application enregistrées"#),
    ("fr", "engineTitle", r#"Moteur"#),
    ("fr", "engineBody", r#"Lit et contrôle les applications sur ce Mac. Il ne s’exécute que lorsqu’une tâche l’utilise."#),
    ("fr", "accessibility", r#"Accessibilité"#),
    ("fr", "screenRecording", r#"Enregistrement d'écran"#),
    ("fr", "accessibilityUse", r#"Lisez les commandes de l’interface, cliquez et tapez."#),
    ("fr", "screenRecordingUse", r#"Capturez la fenêtre de l'application sélectionnée."#),
    ("fr", "drag", r#"Faites glisser {application} dans la liste de Réglages Système ou activez-y son interrupteur."#),
    ("fr", "dragAbove", r#"Faites glisser {application} dans la liste ci-dessus"#),
    ("fr", "permissionHint", r#"Gérez les autorisations d’accessibilité et d’enregistrement de l’écran dans les réglages système."#),
    ("fr", "granted", r#"Autorisé"#),
    ("fr", "unknown", r#"Inconnu"#),
    ("fr", "request", r#"Demander l'autorisation"#),
    ("fr", "settings", r#"Ouvrir les paramètres système"#),
    ("fr", "retry", r#"Réessayer"#),
    ("fr", "allowedApps", r#"Toujours autoriser"#),
    ("fr", "blockedApps", r#"Toujours refuser"#),
    ("fr", "noApps", r#"Aucune application toujours autorisée ou bloquée."#),
    ("fr", "revoke", r#"Révoquer"#),
    ("fr", "revoked", r#"Autorisation enregistrée supprimée ; les prochaines demandes redemanderont confirmation"#),
    ("fr", "requested", r#"Réglages Système ouvert. Faites glisser DSH dans la liste ou activez son interrupteur."#),
    ("fr", "opened", r#"Paramètres système ouverts"#),
    ("fr", "applicationsFailed", r#"Impossible de charger l'accès à l'application : {message}"#),
    ("fr", "iconsFailed", r#"Impossible de charger les icônes d'application : {message}"#),
    ("fr", "failed", r#"Impossible de mettre à jour les autorisations : {message}"#),
    ("fr", "queryFailed", r#"Impossible de vérifier les autorisations : {message}"#),
    ("fr", "providerLookupFailed", r#"Impossible d’identifier le fournisseur de Computer Use : {message}"#),
    ("fr", "windowsHelperBuild", r#"Si vous avez installé DSH avec npm, compilez le programme auxiliaire Windows à partir des sources de la même version de DSH. Dans {directory}, utilisez le SDK .NET 10 et exécutez {x64} ou {arm64} selon votre architecture."#),
    ("fr", "windowsHelperPath", r#"Dans le fichier {patch} du profil actif, trouvez ou ajoutez l’entrée d’identifiant {entry}. Dans sa section {config}, indiquez le chemin absolu de {exe} dans {path}."#),
    ("fr", "windowsDesktop", r#"Bureau interactif"#),
    ("fr", "windowsDesktopUse", r#"L’observation et la saisie nécessitent un bureau déverrouillé."#),
    ("fr", "windowsCapture", r#"Capture de fenêtres"#),
    ("fr", "available", r#"Disponible"#),
    ("fr", "unavailable", r#"Indisponible"#),
    ("fr", "locked", r#"Verrouillé ou déconnecté"#),
    ("fr", "elevated", r#"Le composant natif s’exécute avec des privilèges d’administrateur."#),
    ("fr", "standardPrivileges", r#"Le composant natif s’exécute avec des privilèges d’utilisateur standard."#),
    ("fr", "windowsInstructions", r#"Gardez le bureau Windows déverrouillé. Certaines saisies nécessitent que l’application soit au premier plan. Les applications disposant de privilèges supérieurs peuvent refuser l’accès."#),

    ("de", "title", r#"Autorisieren Sie die Computernutzung"#),
    ("de", "intro", r#"Automatisieren Sie Aktionen in von Ihnen gewählten Apps, oft im Hintergrund, ohne sie in den Vordergrund zu holen."#),
    ("de", "introCaution", r#"Stellen Sie sicher, dass die App Automatisierung erlaubt, und gehen Sie vorsichtig vor."#),
    ("de", "systemPermissions", r#"Systemberechtigungen"#),
    ("de", "permissionsIntro", r#"Computer Use benötigt die folgenden Systemberechtigungen:"#),
    ("de", "preferencesTitle", r#"Einstellungen"#),
    ("de", "showPreviewTitle", r#"Live-Vorschauen anzeigen"#),
    ("de", "showPreviewBody", r#"Zeigt Live-Vorschauen automatisierter Anwendungsfenster in DeepSeek Harness an."#),
    ("de", "accessibilityPermission", r#"Erlauben Sie {application}, Oberflächeninhalte zu lesen, zu klicken und zu tippen."#),
    ("de", "screenRecordingPermission", r#"Erlauben Sie {application}, das Fenster der ausgewählten Anwendung aufzunehmen."#),
    ("de", "applicationsTitle", r#"Gespeicherte App-Berechtigungen"#),
    ("de", "engineTitle", r#"Engine"#),
    ("de", "engineBody", r#"Liest und bedient Apps auf diesem Mac. Sie läuft nur, während eine Aufgabe sie verwendet."#),
    ("de", "accessibility", r#"Barrierefreiheit"#),
    ("de", "screenRecording", r#"Bildschirmaufzeichnung"#),
    ("de", "accessibilityUse", r#"Lesen Sie die Steuerelemente der Benutzeroberfläche, klicken Sie und geben Sie ein."#),
    ("de", "screenRecordingUse", r#"Erfassen Sie das ausgewählte Anwendungsfenster."#),
    ("de", "drag", r#"Ziehen Sie {application} in die Liste der Systemeinstellungen oder aktivieren Sie dort den Schalter."#),
    ("de", "dragAbove", r#"Ziehen Sie {application} in die Liste oben"#),
    ("de", "permissionHint", r#"Verwalten Sie die Berechtigungen für Bedienungshilfen und Bildschirmaufnahme in den Systemeinstellungen."#),
    ("de", "granted", r#"Erlaubt"#),
    ("de", "unknown", r#"Unbekannt"#),
    ("de", "request", r#"Bitte um Erlaubnis"#),
    ("de", "settings", r#"Öffnen Sie die Systemeinstellungen"#),
    ("de", "retry", r#"Erneut versuchen"#),
    ("de", "allowedApps", r#"Immer zulassen"#),
    ("de", "blockedApps", r#"Immer ablehnen"#),
    ("de", "noApps", r#"Keine immer erlaubten oder blockierten Anwendungen."#),
    ("de", "revoke", r#"Widerrufen"#),
    ("de", "revoked", r#"Gespeicherte Berechtigung entfernt; künftige Anfragen fragen erneut nach"#),
    ("de", "requested", r#"Systemeinstellungen geöffnet. Ziehen Sie DSH in die Liste oder aktivieren Sie den Schalter."#),
    ("de", "opened", r#"Systemeinstellungen geöffnet"#),
    ("de", "applicationsFailed", r#"Anwendungszugriff konnte nicht geladen werden: {message}"#),
    ("de", "iconsFailed", r#"Anwendungssymbole konnten nicht geladen werden: {message}"#),
    ("de", "failed", r#"Berechtigungen konnten nicht aktualisiert werden: {message}"#),
    ("de", "queryFailed", r#"Berechtigungen konnten nicht überprüft werden: {message}"#),
    ("de", "providerLookupFailed", r#"Der Computer-Use-Anbieter konnte nicht ermittelt werden: {message}"#),
    ("de", "windowsHelperBuild", r#"Wenn Sie DSH über npm installiert haben, bauen Sie das Windows-Hilfsprogramm aus dem Quellcode der passenden DSH-Version. Führen Sie in {directory} mit dem .NET 10 SDK je nach Architektur {x64} oder {arm64} aus."#),
    ("de", "windowsHelperPath", r#"Suchen oder erstellen Sie in der Datei {patch} des aktiven Profils den Eintrag mit der ID {entry}. Setzen Sie dort unter {config} den Wert von {path} auf den absoluten Pfad zu {exe}."#),
    ("de", "windowsDesktop", r#"Interaktiver Desktop"#),
    ("de", "windowsDesktopUse", r#"Für Beobachtung und Eingaben muss der Desktop entsperrt sein."#),
    ("de", "windowsCapture", r#"Fensteraufnahme"#),
    ("de", "available", r#"Verfügbar"#),
    ("de", "unavailable", r#"Nicht verfügbar"#),
    ("de", "locked", r#"Gesperrt oder getrennt"#),
    ("de", "elevated", r#"Die native Komponente wird mit Administratorrechten ausgeführt."#),
    ("de", "standardPrivileges", r#"Die native Komponente wird mit Standardbenutzerrechten ausgeführt."#),
    ("de", "windowsInstructions", r#"Lassen Sie den Windows-Desktop entsperrt. Manche Eingaben erfordern die Zielanwendung im Vordergrund. Anwendungen mit höheren Berechtigungen können den Zugriff verweigern."#),

    ("ru", "title", r#"Разрешить использование компьютера"#),
    ("ru", "intro", r#"Автоматизирует действия в выбранных вами приложениях, часто в фоновом режиме, не выводя их на передний план."#),
    ("ru", "introCaution", r#"Убедитесь, что приложение разрешает автоматизацию, и соблюдайте осторожность."#),
    ("ru", "systemPermissions", r#"Системные разрешения"#),
    ("ru", "permissionsIntro", r#"Для работы Computer Use требуются следующие системные разрешения:"#),
    ("ru", "preferencesTitle", r#"Настройки"#),
    ("ru", "showPreviewTitle", r#"Показывать предпросмотр в реальном времени"#),
    ("ru", "showPreviewBody", r#"Показывает в DeepSeek Harness предпросмотр окон автоматизируемых приложений в реальном времени."#),
    ("ru", "accessibilityPermission", r#"Разрешите приложению {application} читать элементы интерфейса, нажимать и вводить текст."#),
    ("ru", "screenRecordingPermission", r#"Разрешите приложению {application} захватывать окно выбранного приложения."#),
    ("ru", "applicationsTitle", r#"Сохранённые разрешения приложений"#),
    ("ru", "engineTitle", r#"Движок"#),
    ("ru", "engineBody", r#"Читает содержимое приложений на этом Mac и управляет ими. Работает, только пока им пользуется задача."#),
    ("ru", "accessibility", r#"Универсальный доступ"#),
    ("ru", "screenRecording", r#"Запись экрана"#),
    ("ru", "accessibilityUse", r#"Прочтите элементы управления интерфейсом, щелкните и введите текст."#),
    ("ru", "screenRecordingUse", r#"Захват выбранного окна приложения."#),
    ("ru", "drag", r#"Перетащите {application} в список в Системных настройках или включите там переключатель."#),
    ("ru", "dragAbove", r#"Перетащите {application} в список выше"#),
    ("ru", "permissionHint", r#"Управляйте разрешениями на универсальный доступ и запись экрана в системных настройках."#),
    ("ru", "granted", r#"Разрешено"#),
    ("ru", "unknown", r#"Неизвестно"#),
    ("ru", "request", r#"Запросить разрешение"#),
    ("ru", "settings", r#"Открыть Системные настройки"#),
    ("ru", "retry", r#"Повторить"#),
    ("ru", "allowedApps", r#"Всегда разрешать"#),
    ("ru", "blockedApps", r#"Всегда отклонять"#),
    ("ru", "noApps", r#"Никаких всегда разрешенных или заблокированных приложений."#),
    ("ru", "revoke", r#"Отозвать"#),
    ("ru", "revoked", r#"Сохранённое разрешение удалено; при следующих запросах вас спросят снова"#),
    ("ru", "requested", r#"Системные настройки открыты. Перетащите DSH в список или включите переключатель."#),
    ("ru", "opened", r#"Системные настройки открыты"#),
    ("ru", "applicationsFailed", r#"Не удалось загрузить сведения о доступе к приложениям: {message}"#),
    ("ru", "iconsFailed", r#"Не удалось загрузить значки приложений: {message}"#),
    ("ru", "failed", r#"Не удалось обновить разрешения: {message}"#),
    ("ru", "queryFailed", r#"Не удалось проверить разрешения: {message}"#),
    ("ru", "providerLookupFailed", r#"Не удалось определить провайдера Computer Use: {message}"#),
    ("ru", "windowsHelperBuild", r#"Если DSH установлен через npm, соберите вспомогательную программу для Windows из исходного кода той же версии DSH. В каталоге {directory} выполните {x64} или {arm64} с помощью .NET 10 SDK в зависимости от архитектуры компьютера."#),
    ("ru", "windowsHelperPath", r#"В файле {patch} активного профиля найдите или добавьте запись с идентификатором {entry}. В её разделе {config} задайте для {path} абсолютный путь к {exe}."#),
    ("ru", "windowsDesktop", r#"Интерактивный рабочий стол"#),
    ("ru", "windowsDesktopUse", r#"Для наблюдения и ввода требуется разблокированный рабочий стол."#),
    ("ru", "windowsCapture", r#"Захват окон"#),
    ("ru", "available", r#"Доступно"#),
    ("ru", "unavailable", r#"Недоступно"#),
    ("ru", "locked", r#"Заблокирован или отключён"#),
    ("ru", "elevated", r#"Нативный компонент работает с правами администратора."#),
    ("ru", "standardPrivileges", r#"Нативный компонент работает с обычными правами пользователя."#),
    ("ru", "windowsInstructions", r#"Не блокируйте рабочий стол Windows. Для некоторых действий требуется вывести целевое приложение на передний план. Приложения с повышенными привилегиями могут отказать в доступе."#),

    ("pt", "title", r#"Autorizar o uso do computador"#),
    ("pt", "intro", r#"Automatize ações nos aplicativos que você escolher, muitas vezes em segundo plano sem trazê-los para o primeiro plano."#),
    ("pt", "introCaution", r#"Certifique-se de que o aplicativo permite automação e proceda com cautela."#),
    ("pt", "systemPermissions", r#"Permissões do sistema"#),
    ("pt", "permissionsIntro", r#"O Computer Use precisa das seguintes permissões do sistema para funcionar:"#),
    ("pt", "preferencesTitle", r#"Preferências"#),
    ("pt", "showPreviewTitle", r#"Mostrar pré-visualizações ao vivo"#),
    ("pt", "showPreviewBody", r#"Mostra pré-visualizações ao vivo das janelas de aplicativos automatizados no DeepSeek Harness."#),
    ("pt", "accessibilityPermission", r#"Permita que {application} leia o conteúdo da interface, clique e digite."#),
    ("pt", "screenRecordingPermission", r#"Permita que {application} capture a janela do aplicativo selecionado."#),
    ("pt", "applicationsTitle", r#"Permissões de aplicativos salvas"#),
    ("pt", "engineTitle", r#"Mecanismo"#),
    ("pt", "engineBody", r#"Lê e controla aplicativos neste Mac. Só é executado enquanto uma tarefa o usa."#),
    ("pt", "accessibility", r#"Acessibilidade"#),
    ("pt", "screenRecording", r#"Gravação de tela"#),
    ("pt", "accessibilityUse", r#"Leia os controles da interface, clique e digite."#),
    ("pt", "screenRecordingUse", r#"Capture a janela do aplicativo selecionado."#),
    ("pt", "drag", r#"Arraste {application} para a lista nos Ajustes do Sistema ou ative o botão ali."#),
    ("pt", "dragAbove", r#"Arraste {application} para a lista acima"#),
    ("pt", "permissionHint", r#"Gerencie as permissões de acessibilidade e gravação de tela nas Configurações do sistema."#),
    ("pt", "granted", r#"Permitido"#),
    ("pt", "unknown", r#"Desconhecido"#),
    ("pt", "request", r#"Solicitar permissão"#),
    ("pt", "settings", r#"Abra as configurações do sistema"#),
    ("pt", "retry", r#"Tentar novamente"#),
    ("pt", "allowedApps", r#"Sempre permitir"#),
    ("pt", "blockedApps", r#"Sempre negar"#),
    ("pt", "noApps", r#"Nenhum aplicativo sempre permitido ou bloqueado."#),
    ("pt", "revoke", r#"Revogar"#),
    ("pt", "revoked", r#"Permissão salva removida; as próximas solicitações perguntarão novamente"#),
    ("pt", "requested", r#"Ajustes do Sistema abertos. Arraste o DSH para a lista ou ative o botão."#),
    ("pt", "opened", r#"Configurações do sistema abertas"#),
    ("pt", "applicationsFailed", r#"Não foi possível carregar o acesso ao aplicativo: {message}"#),
    ("pt", "iconsFailed", r#"Não foi possível carregar os ícones do aplicativo: {message}"#),
    ("pt", "failed", r#"Não foi possível atualizar as permissões: {message}"#),
    ("pt", "queryFailed", r#"Não foi possível verificar as permissões: {message}"#),
    ("pt", "providerLookupFailed", r#"Não foi possível identificar o provedor do Computer Use: {message}"#),
    ("pt", "windowsHelperBuild", r#"Se você instalou o DSH pelo npm, compile o auxiliar do Windows a partir do código-fonte da mesma versão do DSH. Em {directory}, use o SDK do .NET 10 e execute {x64} ou {arm64} conforme a arquitetura do computador."#),
    ("pt", "windowsHelperPath", r#"No arquivo {patch} do perfil ativo, localize ou adicione a entrada com o ID {entry}. Em {config}, defina {path} como o caminho absoluto de {exe}."#),
    ("pt", "windowsDesktop", r#"Área de trabalho interativa"#),
    ("pt", "windowsDesktopUse", r#"A observação e a entrada exigem uma área de trabalho desbloqueada."#),
    ("pt", "windowsCapture", r#"Captura de janelas"#),
    ("pt", "available", r#"Disponível"#),
    ("pt", "unavailable", r#"Indisponível"#),
    ("pt", "locked", r#"Bloqueada ou desconectada"#),
    ("pt", "elevated", r#"O componente nativo está sendo executado com privilégios de administrador."#),
    ("pt", "standardPrivileges", r#"O componente nativo está sendo executado com privilégios de usuário padrão."#),
    ("pt", "windowsInstructions", r#"Mantenha a área de trabalho do Windows desbloqueada. Algumas entradas exigem que o aplicativo de destino esteja em primeiro plano. Aplicativos com privilégios mais altos podem recusar o acesso."#),
    // Activation setup, application approval, and close/later controls.
    ("en", "approvalRisks", r#"Risks"#),
    ("en", "approvalRiskTitle", r#"Computer use risks"#),
    ("en", "approvalRiskNotice", r#"The agent can access only apps you approve, and can read and control them in the background.

Online games, messaging apps, and other apps may restrict automation. Violating their rules could result in your account with that app being suspended or banned.

Proceed at your own risk. To stop automated control at any time, press Stop in DeepSeek Harness."#),
    ("en", "windowsSetupTitle", r#"Check Windows desktop access"#),
    ("en", "windowsSetupBody", r#"Unlock the Windows desktop, then check again. DSH asks before accessing each application."#),
    ("en", "windowsSessionUnknown", r#"No interactive Windows desktop was verified. Run DSH in a signed-in desktop session, then check again."#),
    ("en", "windowsCaptureUnavailable", r#"This Windows session does not support window capture. Check the Windows version and graphics driver, then check again."#),
    ("en", "applicationInteraction", r#"Application interaction"#),
    ("en", "setupTitle", r#"Set up computer use before use"#),
    ("en", "setupBody", r#"Computer use is enabled. Before using it, grant Accessibility and Screen Recording permissions. Open the plugin details to complete setup."#),
    ("en", "setupQueryFailed", r#"computer use is enabled, but system permissions could not be checked. Open the plugin details to see the error and retry."#),
    ("en", "openSetup", r#"Open settings"#),
    ("en", "later", r#"Later"#),
    ("en", "close", r#"Close"#),
    ("zh", "approvalRisks", r#"风险提示"#),
    ("zh", "approvalRiskTitle", r#"Computer Use 风险提示"#),
    ("zh", "approvalRiskNotice", r#"智能体只能访问你已授权的应用，并可在后台读取应用内容、操作应用。

网络游戏、即时通讯等应用可能对自动化操作有所限制。违反相关规则可能导致你在该应用中的账号被暂停使用或封禁。

请自行承担使用风险。如需停止自动化操作，可随时点击 DeepSeek Harness 中的停止按钮。"#),
    ("zh", "windowsSetupTitle", r#"检查 Windows 桌面访问状态"#),
    ("zh", "windowsSetupBody", r#"请解锁 Windows 桌面，然后重新检测。DSH 会在访问每个应用前询问授权。"#),
    ("zh", "windowsSessionUnknown", r#"尚未确认可交互的 Windows 桌面。请在已登录的桌面会话中运行 DSH，然后重新检测。"#),
    ("zh", "windowsCaptureUnavailable", r#"当前 Windows 会话不支持窗口截图。请检查 Windows 版本和显卡驱动，然后重新检测。"#),
    ("zh", "applicationInteraction", r#"应用交互"#),
    ("zh", "setupTitle", r#"使用 Computer Use 前需要设置"#),
    ("zh", "setupBody", r#"Computer Use 插件已开启。使用前请授予辅助功能和屏幕录制权限。请前往插件详情页完成设置。"#),
    ("zh", "setupQueryFailed", r#"Computer Use 插件已开启，但暂时无法检测系统权限。请前往插件详情页查看原因并重试。"#),
    ("zh", "openSetup", r#"前往设置"#),
    ("zh", "later", r#"稍后"#),
    ("zh", "close", r#"关闭"#),
    ("ja", "approvalRisks", r#"リスク"#),
    ("ja", "approvalRiskTitle", r#"コンピュータ操作のリスク"#),
    ("ja", "approvalRiskNotice", r#"エージェントがアクセスできるのは、あなたが許可したアプリだけです。許可したアプリの内容を読み取ったり、バックグラウンドで操作したりできます。

オンラインゲームやメッセージアプリなどでは、自動操作が制限されている場合があります。規約に違反すると、そのアプリのアカウントが一時停止または永久停止になる可能性があります。

自己責任でご利用ください。自動操作は、DeepSeek Harness の停止ボタンでいつでも止められます。"#),
    ("ja", "windowsSetupTitle", r#"Windows デスクトップへのアクセスを確認"#),
    ("ja", "windowsSetupBody", r#"Windows デスクトップのロックを解除して再確認してください。DSH は各アプリへのアクセス前に確認します。"#),
    ("ja", "windowsSessionUnknown", r#"操作可能な Windows デスクトップを確認できませんでした。サインイン済みのデスクトップセッションで DSH を実行し、再確認してください。"#),
    ("ja", "windowsCaptureUnavailable", r#"この Windows セッションはウィンドウキャプチャに対応していません。Windows のバージョンとグラフィックスドライバーを確認して再試行してください。"#),
    ("ja", "applicationInteraction", r#"アプリの操作"#),
    ("ja", "setupTitle", r#"使用前にComputer Useを設定"#),
    ("ja", "setupBody", r#"Computer Use は有効です。使用前にアクセシビリティと画面収録の権限を許可してください。プラグインの詳細を開いて設定を完了してください。"#),
    ("ja", "setupQueryFailed", r#"Computer Useは有効ですが、システム権限を確認できませんでした。プラグインの詳細を開いてエラーを確認し、再試行してください。"#),
    ("ja", "openSetup", r#"設定を開く"#),
    ("ja", "later", r#"後で"#),
    ("ja", "close", r#"閉じる"#),
    ("es", "approvalRisks", r#"Riesgos"#),
    ("es", "approvalRiskTitle", r#"Riesgos del control del equipo"#),
    ("es", "approvalRiskNotice", r#"El agente solo puede acceder a las aplicaciones que autorices, y puede leer su contenido y controlarlas en segundo plano.

Los juegos en línea, las aplicaciones de mensajería y otras aplicaciones pueden restringir la automatización. Incumplir sus normas podría provocar la suspensión o el bloqueo permanente de tu cuenta en esa aplicación.

Continúa bajo tu propia responsabilidad. Para detener el control automatizado en cualquier momento, pulsa Detener en DeepSeek Harness."#),
    ("es", "windowsSetupTitle", r#"Comprobar el acceso al escritorio de Windows"#),
    ("es", "windowsSetupBody", r#"Desbloquea el escritorio de Windows y vuelve a comprobarlo. DSH pide permiso antes de acceder a cada aplicación."#),
    ("es", "windowsSessionUnknown", r#"No se ha verificado un escritorio interactivo de Windows. Ejecuta DSH en una sesión de escritorio iniciada y vuelve a comprobarlo."#),
    ("es", "windowsCaptureUnavailable", r#"Esta sesión de Windows no admite la captura de ventanas. Comprueba la versión de Windows y el controlador gráfico, y vuelve a intentarlo."#),
    ("es", "applicationInteraction", r#"Interacción con aplicaciones"#),
    ("es", "setupTitle", r#"Configurar el uso de la computadora antes de usarla"#),
    ("es", "setupBody", r#"El uso de la computadora está habilitado. Antes de usarlo, otorgue permisos de Accesibilidad y Grabación de pantalla. Abra los detalles del complemento para completar la configuración."#),
    ("es", "setupQueryFailed", r#"El uso de la computadora está habilitado, pero no se pudieron verificar los permisos del sistema. Abra los detalles del complemento para ver el error y vuelva a intentarlo."#),
    ("es", "openSetup", r#"Abrir configuración"#),
    ("es", "later", r#"Más tarde"#),
    ("es", "close", r#"Cerrar"#),
    ("fr", "approvalRisks", r#"Risques"#),
    ("fr", "approvalRiskTitle", r#"Risques du contrôle de l’ordinateur"#),
    ("fr", "approvalRiskNotice", r#"L’agent ne peut accéder qu’aux applications que vous autorisez. Il peut en lire le contenu et les contrôler en arrière-plan.

Les jeux en ligne, les messageries et d’autres applications peuvent limiter l’automatisation. Le non-respect de leurs règles pourrait entraîner la suspension ou le bannissement de votre compte dans l’application concernée.

Utilisez cette fonction à vos risques et périls. Vous pouvez interrompre le contrôle automatisé à tout moment en cliquant sur Arrêter dans DeepSeek Harness."#),
    ("fr", "windowsSetupTitle", r#"Vérifier l’accès au bureau Windows"#),
    ("fr", "windowsSetupBody", r#"Déverrouillez le bureau Windows, puis vérifiez à nouveau. DSH demande une autorisation avant d’accéder à chaque application."#),
    ("fr", "windowsSessionUnknown", r#"Aucun bureau Windows interactif n’a été vérifié. Exécutez DSH dans une session de bureau ouverte, puis vérifiez à nouveau."#),
    ("fr", "windowsCaptureUnavailable", r#"Cette session Windows ne prend pas en charge la capture de fenêtres. Vérifiez la version de Windows et le pilote graphique, puis réessayez."#),
    ("fr", "applicationInteraction", r#"Interaction avec les applications"#),
    ("fr", "setupTitle", r#"Configurer l'utilisation de l'ordinateur avant utilisation"#),
    ("fr", "setupBody", r#"L'utilisation de l'ordinateur est activée. Avant de l'utiliser, accordez les autorisations d'accessibilité et d'enregistrement d'écran. Ouvrez les détails du plugin pour terminer la configuration."#),
    ("fr", "setupQueryFailed", r#"L'utilisation de l'ordinateur est activée, mais les autorisations système n'ont pas pu être vérifiées. Ouvrez les détails du plugin pour voir l'erreur et réessayez."#),
    ("fr", "openSetup", r#"Ouvrir les paramètres"#),
    ("fr", "later", r#"Plus tard"#),
    ("fr", "close", r#"Fermer"#),
    ("de", "approvalRisks", r#"Risiken"#),
    ("de", "approvalRiskTitle", r#"Risiken der Computersteuerung"#),
    ("de", "approvalRiskNotice", r#"Der Agent kann nur auf Apps zugreifen, die Sie freigeben. Er kann deren Inhalte lesen und die Apps im Hintergrund steuern.

Online-Spiele, Messenger und andere Apps können die Automatisierung einschränken. Bei Verstößen gegen ihre Regeln könnte Ihr Konto bei der jeweiligen App vorübergehend oder dauerhaft gesperrt werden.

Die Nutzung erfolgt auf eigenes Risiko. Über Stopp in DeepSeek Harness können Sie die automatisierte Steuerung jederzeit beenden."#),
    ("de", "windowsSetupTitle", r#"Windows-Desktopzugriff prüfen"#),
    ("de", "windowsSetupBody", r#"Entsperren Sie den Windows-Desktop und prüfen Sie erneut. DSH fragt vor dem Zugriff auf jede Anwendung nach einer Erlaubnis."#),
    ("de", "windowsSessionUnknown", r#"Es wurde kein interaktiver Windows-Desktop bestätigt. Führen Sie DSH in einer angemeldeten Desktopsitzung aus und prüfen Sie erneut."#),
    ("de", "windowsCaptureUnavailable", r#"Diese Windows-Sitzung unterstützt keine Fensteraufnahme. Prüfen Sie die Windows-Version und den Grafiktreiber und versuchen Sie es erneut."#),
    ("de", "applicationInteraction", r#"Anwendungsinteraktion"#),
    ("de", "setupTitle", r#"Richten Sie die Computernutzung vor der Nutzung ein"#),
    ("de", "setupBody", r#"Die Computernutzung ist aktiviert. Erteilen Sie vor der Verwendung die Berechtigungen für Barrierefreiheit und Bildschirmaufzeichnung. Öffnen Sie die Plugin-Details, um die Einrichtung abzuschließen."#),
    ("de", "setupQueryFailed", r#"Die Computernutzung ist aktiviert, aber die Systemberechtigungen konnten nicht überprüft werden. Öffnen Sie die Plugin-Details, um den Fehler anzuzeigen, und versuchen Sie es erneut."#),
    ("de", "openSetup", r#"Einstellungen öffnen"#),
    ("de", "later", r#"Später"#),
    ("de", "close", r#"Schließen"#),
    ("ru", "approvalRisks", r#"Риски"#),
    ("ru", "approvalRiskTitle", r#"Риски Computer Use"#),
    ("ru", "approvalRiskNotice", r#"Агент получает доступ только к приложениям, которые вы разрешили, и может читать их содержимое и управлять ими в фоновом режиме.

В онлайн-играх, мессенджерах и других приложениях могут действовать ограничения на автоматизацию. Нарушение их правил может привести к временной или постоянной блокировке вашего аккаунта в соответствующем приложении.

Вы пользуетесь этой возможностью на свой страх и риск. Чтобы в любой момент остановить автоматизированное управление, нажмите кнопку остановки в DeepSeek Harness."#),
    ("ru", "windowsSetupTitle", r#"Проверить доступ к рабочему столу Windows"#),
    ("ru", "windowsSetupBody", r#"Разблокируйте рабочий стол Windows и повторите проверку. DSH запрашивает разрешение перед доступом к каждому приложению."#),
    ("ru", "windowsSessionUnknown", r#"Интерактивный рабочий стол Windows не подтверждён. Запустите DSH в сеансе вошедшего в систему пользователя и повторите проверку."#),
    ("ru", "windowsCaptureUnavailable", r#"Этот сеанс Windows не поддерживает захват окон. Проверьте версию Windows и графический драйвер, затем повторите проверку."#),
    ("ru", "applicationInteraction", r#"Взаимодействие с приложениями"#),
    ("ru", "setupTitle", r#"Настройте Computer Use перед использованием"#),
    ("ru", "setupBody", r#"Использование компьютера включено. Перед использованием предоставьте разрешения на универсальный доступ и запись экрана. Откройте сведения о плагине, чтобы завершить настройку."#),
    ("ru", "setupQueryFailed", r#"Использование компьютера разрешено, но системные разрешения проверить не удалось. Откройте сведения о плагине, чтобы увидеть ошибку, и повторите попытку."#),
    ("ru", "openSetup", r#"Открыть настройки"#),
    ("ru", "later", r#"Позже"#),
    ("ru", "close", r#"Закрыть"#),
    ("pt", "approvalRisks", r#"Riscos"#),
    ("pt", "approvalRiskTitle", r#"Riscos do controle do computador"#),
    ("pt", "approvalRiskNotice", r#"O agente só pode acessar os aplicativos que você autorizar e pode ler seu conteúdo e controlá-los em segundo plano.

Jogos on-line, aplicativos de mensagens e outros aplicativos podem restringir a automação. Violar essas regras pode levar à suspensão ou ao banimento da sua conta no aplicativo em questão.

Use por sua conta e risco. Para interromper o controle automatizado a qualquer momento, clique em Parar no DeepSeek Harness."#),
    ("pt", "windowsSetupTitle", r#"Verificar acesso à área de trabalho do Windows"#),
    ("pt", "windowsSetupBody", r#"Desbloqueie a área de trabalho do Windows e verifique novamente. O DSH pede permissão antes de acessar cada aplicativo."#),
    ("pt", "windowsSessionUnknown", r#"Nenhuma área de trabalho interativa do Windows foi confirmada. Execute o DSH em uma sessão com login e verifique novamente."#),
    ("pt", "windowsCaptureUnavailable", r#"Esta sessão do Windows não oferece suporte à captura de janelas. Verifique a versão do Windows e o driver gráfico e tente novamente."#),
    ("pt", "applicationInteraction", r#"Interação com aplicativos"#),
    ("pt", "setupTitle", r#"Configure o uso do computador antes de usar"#),
    ("pt", "setupBody", r#"O uso do computador está ativado. Antes de usá-lo, conceda permissões de Acessibilidade e Gravação de tela. Abra os detalhes do plugin para concluir a configuração."#),
    ("pt", "setupQueryFailed", r#"O uso do computador está ativado, mas não foi possível verificar as permissões do sistema. Abra os detalhes do plugin para ver o erro e tente novamente."#),
    ("pt", "openSetup", r#"Abrir configurações"#),
    ("pt", "later", r#"Mais tarde"#),
    ("pt", "close", r#"Fechar"#),
    ("en", "firstUse.title", r#"New feature: computer use"#),
    ("en", "firstUse.lead", r#"DeepSeek Harness can now operate desktop apps for you."#),
    ("en", "firstUse.macosPermissions", r#"Computer use needs the Accessibility and Screen Recording permissions. Open Plugin settings and grant them before you start."#),
    ("en", "firstUse.approvalLabel", r#"Per-app approval"#),
    ("en", "firstUse.approvalBody", r#"You'll be asked to approve any app before the agent accesses it."#),
    ("en", "firstUse.backgroundLabel", r#"Background first"#),
    ("en", "firstUse.backgroundBody", r#"Actions run in the background whenever possible and won't take over your mouse or keyboard unless you allow it."#),
    ("en", "firstUse.stopLabel", r#"Stop anytime"#),
    ("en", "firstUse.stopBody", r#"Pressing Stop in the conversation stops all operations."#),
    ("en", "firstUse.settingsHint", r#"In Plugins → Computer use, you can turn this feature on or off and configure app permissions and preferences."#),
    ("en", "firstUse.openSettings", r#"Plugin settings"#),
    ("en", "firstUse.acknowledge", r#"Got it"#),
    ("en", "firstUse.acknowledgeCountdown", r#"Got it ({seconds}s)"#),
    ("zh", "firstUse.title", r#"新功能：自动电脑操作"#),
    ("zh", "firstUse.lead", r#"DeepSeek Harness 现在可以协助你操作桌面应用。"#),
    ("zh", "firstUse.macosPermissions", r#"自动电脑操作需要「辅助功能」和「屏幕录制」权限，请先前往插件设置完成授权。"#),
    ("zh", "firstUse.approvalLabel", r#"按应用授权"#),
    ("zh", "firstUse.approvalBody", r#"智能体访问任何应用前，都会先征得你的同意。"#),
    ("zh", "firstUse.backgroundLabel", r#"优先后台运行"#),
    ("zh", "firstUse.backgroundBody", r#"操作会尽量在后台完成，除非你允许，否则不会接管你的鼠标和键盘。"#),
    ("zh", "firstUse.stopLabel", r#"随时停止"#),
    ("zh", "firstUse.stopBody", r#"在对话中点击停止即可终止所有操作。"#),
    ("zh", "firstUse.settingsHint", r#"在「插件 → 自动电脑操作」中，你可以随时开启或关闭此功能，并配置应用权限和偏好设置。"#),
    ("zh", "firstUse.openSettings", r#"插件设置"#),
    ("zh", "firstUse.acknowledge", r#"知道了"#),
    ("zh", "firstUse.acknowledgeCountdown", r#"知道了 ({seconds}s)"#),
    ("ja", "firstUse.title", r#"新機能：Computer Use"#),
    ("ja", "firstUse.lead", r#"DeepSeek Harness がデスクトップアプリを代わりに操作できるようになりました。"#),
    ("ja", "firstUse.macosPermissions", r#"Computer Use には「アクセシビリティ」と「画面収録」の権限が必要です。先にプラグイン設定を開いて許可してください。"#),
    ("ja", "firstUse.approvalLabel", r#"アプリごとの承認"#),
    ("ja", "firstUse.approvalBody", r#"エージェントがアプリにアクセスする前に、あなたの承認を求めます。"#),
    ("ja", "firstUse.backgroundLabel", r#"バックグラウンド優先"#),
    ("ja", "firstUse.backgroundBody", r#"操作は可能な限りバックグラウンドで実行され、許可しない限りマウスやキーボードを乗っ取ることはありません。"#),
    ("ja", "firstUse.stopLabel", r#"いつでも停止可能"#),
    ("ja", "firstUse.stopBody", r#"会話画面の停止ボタンを押すと、すべての操作が停止します。"#),
    ("ja", "firstUse.settingsHint", r#"「プラグイン → Computer Use」で、この機能のオン／オフやアプリ権限・環境設定を変更できます。"#),
    ("ja", "firstUse.openSettings", r#"プラグイン設定"#),
    ("ja", "firstUse.acknowledge", r#"わかりました"#),
    ("ja", "firstUse.acknowledgeCountdown", r#"わかりました ({seconds}s)"#),
    ("es", "firstUse.title", r#"Nueva función: uso de la computadora"#),
    ("es", "firstUse.lead", r#"DeepSeek Harness ahora puede operar aplicaciones de escritorio por ti."#),
    ("es", "firstUse.macosPermissions", r#"El uso de la computadora necesita los permisos de Accesibilidad y Grabación de pantalla. Abre primero la configuración del complemento y concédelos."#),
    ("es", "firstUse.approvalLabel", r#"Aprobación por aplicación"#),
    ("es", "firstUse.approvalBody", r#"Se te pedirá aprobación para cualquier aplicación antes de que el agente acceda a ella."#),
    ("es", "firstUse.backgroundLabel", r#"Primero en segundo plano"#),
    ("es", "firstUse.backgroundBody", r#"Las acciones se ejecutan en segundo plano siempre que es posible y no tomarán el control de tu ratón ni teclado a menos que lo permitas."#),
    ("es", "firstUse.stopLabel", r#"Detener en cualquier momento"#),
    ("es", "firstUse.stopBody", r#"Al pulsar Detener en la conversación, se detendrán todas las operaciones."#),
    ("es", "firstUse.settingsHint", r#"En Complementos → Uso de la computadora, puedes activar o desactivar esta función y configurar los permisos de aplicaciones y las preferencias."#),
    ("es", "firstUse.openSettings", r#"Configuración del complemento"#),
    ("es", "firstUse.acknowledge", r#"Entendido"#),
    ("es", "firstUse.acknowledgeCountdown", r#"Entendido ({seconds}s)"#),
    ("fr", "firstUse.title", r#"Nouvelle fonctionnalité : utilisation de l’ordinateur"#),
    ("fr", "firstUse.lead", r#"DeepSeek Harness peut désormais utiliser des applications de bureau pour vous."#),
    ("fr", "firstUse.macosPermissions", r#"L’utilisation de l’ordinateur nécessite les autorisations Accessibilité et Enregistrement d’écran. Ouvrez d’abord les paramètres du plugin pour les accorder."#),
    ("fr", "firstUse.approvalLabel", r#"Approbation par application"#),
    ("fr", "firstUse.approvalBody", r#"Votre accord sera demandé pour toute application avant que l’agent n’y accède."#),
    ("fr", "firstUse.backgroundLabel", r#"En arrière-plan en priorité"#),
    ("fr", "firstUse.backgroundBody", r#"Les actions s’exécutent en arrière-plan dès que possible et ne prennent pas le contrôle de votre souris ni de votre clavier sans votre autorisation."#),
    ("fr", "firstUse.stopLabel", r#"Arrêt à tout moment"#),
    ("fr", "firstUse.stopBody", r#"Cliquer sur Arrêter dans la conversation interrompt toutes les opérations."#),
    ("fr", "firstUse.settingsHint", r#"Dans Plugins → Utilisation de l’ordinateur, vous pouvez activer ou désactiver cette fonctionnalité et configurer les autorisations d’application et les préférences."#),
    ("fr", "firstUse.openSettings", r#"Paramètres du plugin"#),
    ("fr", "firstUse.acknowledge", r#"Compris"#),
    ("fr", "firstUse.acknowledgeCountdown", r#"Compris ({seconds}s)"#),
    ("de", "firstUse.title", r#"Neue Funktion: Computernutzung"#),
    ("de", "firstUse.lead", r#"DeepSeek Harness kann jetzt Desktop-Apps für Sie bedienen."#),
    ("de", "firstUse.macosPermissions", r#"Die Computernutzung benötigt die Berechtigungen „Bedienungshilfen“ und „Bildschirmaufnahme“. Öffnen Sie zuerst die Plugin-Einstellungen und erteilen Sie sie."#),
    ("de", "firstUse.approvalLabel", r#"Freigabe pro App"#),
    ("de", "firstUse.approvalBody", r#"Vor dem Zugriff des Agenten auf eine App werden Sie um Ihre Freigabe gebeten."#),
    ("de", "firstUse.backgroundLabel", r#"Zuerst im Hintergrund"#),
    ("de", "firstUse.backgroundBody", r#"Aktionen laufen nach Möglichkeit im Hintergrund und übernehmen weder Maus noch Tastatur, sofern Sie es nicht erlauben."#),
    ("de", "firstUse.stopLabel", r#"Jederzeit stoppen"#),
    ("de", "firstUse.stopBody", r#"Ein Klick auf Stopp in der Unterhaltung beendet alle laufenden Vorgänge."#),
    ("de", "firstUse.settingsHint", r#"Unter Plugins → Computernutzung können Sie diese Funktion ein- oder ausschalten sowie App-Berechtigungen und Einstellungen konfigurieren."#),
    ("de", "firstUse.openSettings", r#"Plugin-Einstellungen"#),
    ("de", "firstUse.acknowledge", r#"Verstanden"#),
    ("de", "firstUse.acknowledgeCountdown", r#"Verstanden ({seconds}s)"#),
    ("ru", "firstUse.title", r#"Новая функция: Computer Use"#),
    ("ru", "firstUse.lead", r#"Теперь DeepSeek Harness может управлять настольными приложениями за вас."#),
    ("ru", "firstUse.macosPermissions", r#"Для работы Computer Use нужны разрешения «Универсальный доступ» и «Запись экрана». Сначала откройте настройки плагина и предоставьте эти разрешения."#),
    ("ru", "firstUse.approvalLabel", r#"Разрешение для каждого приложения"#),
    ("ru", "firstUse.approvalBody", r#"Перед доступом к любому приложению агент запросит ваше разрешение."#),
    ("ru", "firstUse.backgroundLabel", r#"Приоритет фонового режима"#),
    ("ru", "firstUse.backgroundBody", r#"Действия по возможности выполняются в фоне и не перехватывают управление мышью или клавиатурой без вашего разрешения."#),
    ("ru", "firstUse.stopLabel", r#"Остановка в любой момент"#),
    ("ru", "firstUse.stopBody", r#"Нажатие кнопки остановки в диалоге прекращает все операции."#),
    ("ru", "firstUse.settingsHint", r#"В разделе «Плагины» → «Computer Use» можно включать или отключать эту функцию, а также настраивать разрешения приложений и параметры."#),
    ("ru", "firstUse.openSettings", r#"Настройки плагина"#),
    ("ru", "firstUse.acknowledge", r#"Понятно"#),
    ("ru", "firstUse.acknowledgeCountdown", r#"Понятно ({seconds} с)"#),
    ("pt", "firstUse.title", r#"Novo recurso: uso do computador"#),
    ("pt", "firstUse.lead", r#"Agora o DeepSeek Harness pode operar aplicativos de área de trabalho para você."#),
    ("pt", "firstUse.macosPermissions", r#"O uso do computador precisa das permissões de Acessibilidade e Gravação de tela. Abra primeiro as configurações do plugin e conceda-as."#),
    ("pt", "firstUse.approvalLabel", r#"Aprovação por aplicativo"#),
    ("pt", "firstUse.approvalBody", r#"Você receberá uma solicitação de aprovação antes de o agente acessar qualquer aplicativo."#),
    ("pt", "firstUse.backgroundLabel", r#"Segundo plano em primeiro lugar"#),
    ("pt", "firstUse.backgroundBody", r#"As ações são executadas em segundo plano sempre que possível e não assumem o controle do seu mouse ou teclado sem a sua permissão."#),
    ("pt", "firstUse.stopLabel", r#"Parar a qualquer momento"#),
    ("pt", "firstUse.stopBody", r#"Clicar em Parar na conversa interrompe todas as operações."#),
    ("pt", "firstUse.settingsHint", r#"Em Plugins → Uso do computador, você pode ativar ou desativar este recurso e configurar permissões de aplicativos e preferências."#),
    ("pt", "firstUse.openSettings", r#"Configurações do plugin"#),
    ("pt", "firstUse.acknowledge", r#"Entendi"#),
    ("pt", "firstUse.acknowledgeCountdown", r#"Entendi ({seconds}s)"#),
];

#[cfg(test)]
mod tests {
    use super::*;

    const SHIPPED: [Locale; 8] = [
        Locale::En,
        Locale::Zh,
        Locale::Ja,
        Locale::Es,
        Locale::Fr,
        Locale::De,
        Locale::Ru,
        Locale::Pt,
    ];

    /// Keys declared in [`keys`], for the completeness test.
    const ALL_KEYS: &[&str] = &[
        keys::COMPUTER_USE,
        keys::COMPUTER_USE_DESCRIPTION,
        keys::ENABLE_COMPUTER_USE,
        keys::INPUT_NOT_SAVED,
        keys::APPS_ACTIVE,
        keys::APPS_IDLE,
        keys::APPS_FINISHED,
        keys::TITLE,
        keys::INTRO,
        keys::INTRO_CAUTION,
        keys::SYSTEM_PERMISSIONS,
        keys::PERMISSIONS_INTRO,
        keys::PREFERENCES_TITLE,
        keys::SHOW_PREVIEW_TITLE,
        keys::SHOW_PREVIEW_BODY,
        keys::ACCESSIBILITY_PERMISSION,
        keys::SCREEN_RECORDING_PERMISSION,
        keys::APPLICATIONS_TITLE,
        keys::ENGINE_TITLE,
        keys::ENGINE_BODY,
        keys::ACCESSIBILITY,
        keys::SCREEN_RECORDING,
        keys::ACCESSIBILITY_USE,
        keys::SCREEN_RECORDING_USE,
        keys::DRAG,
        keys::DRAG_ABOVE,
        keys::PERMISSION_HINT,
        keys::GRANTED,
        keys::UNKNOWN,
        keys::REQUEST,
        keys::SETTINGS,
        keys::RETRY,
        keys::ALLOWED_APPS,
        keys::BLOCKED_APPS,
        keys::NO_APPS,
        keys::REVOKE,
        keys::REVOKED,
        keys::REQUESTED,
        keys::OPENED,
        keys::APPLICATIONS_FAILED,
        keys::ICONS_FAILED,
        keys::FAILED,
        keys::QUERY_FAILED,
        keys::PROVIDER_LOOKUP_FAILED,
        keys::WINDOWS_HELPER_BUILD,
        keys::WINDOWS_HELPER_PATH,
        keys::WINDOWS_DESKTOP,
        keys::WINDOWS_DESKTOP_USE,
        keys::WINDOWS_CAPTURE,
        keys::AVAILABLE,
        keys::UNAVAILABLE,
        keys::LOCKED,
        keys::ELEVATED,
        keys::STANDARD_PRIVILEGES,
        keys::WINDOWS_INSTRUCTIONS,
        keys::SETUP_TITLE,
        keys::SETUP_BODY,
        keys::SETUP_QUERY_FAILED,
        keys::WINDOWS_SETUP_TITLE,
        keys::WINDOWS_SETUP_BODY,
        keys::WINDOWS_SESSION_UNKNOWN,
        keys::WINDOWS_CAPTURE_UNAVAILABLE,
        keys::OPEN_SETUP,
        keys::LATER,
        keys::CLOSE,
        keys::APPLICATION_INTERACTION,
        keys::APPROVAL_RISKS,
        keys::APPROVAL_RISK_TITLE,
        keys::APPROVAL_RISK_NOTICE,
        keys::FIRST_USE_TITLE,
        keys::FIRST_USE_LEAD,
        keys::FIRST_USE_MACOS_PERMISSIONS,
        keys::FIRST_USE_APPROVAL_LABEL,
        keys::FIRST_USE_APPROVAL_BODY,
        keys::FIRST_USE_BACKGROUND_LABEL,
        keys::FIRST_USE_BACKGROUND_BODY,
        keys::FIRST_USE_STOP_LABEL,
        keys::FIRST_USE_STOP_BODY,
        keys::FIRST_USE_SETTINGS_HINT,
        keys::FIRST_USE_OPEN_SETTINGS,
        keys::FIRST_USE_ACKNOWLEDGE,
        keys::FIRST_USE_ACKNOWLEDGE_COUNTDOWN,
    ];

    #[test]
    fn namespace_matches_the_oracle() {
        assert_eq!(NAMESPACE, "cuaPermissions");
    }

    #[test]
    fn every_shipped_locale_carries_every_declared_key() {
        for locale in SHIPPED {
            for key in ALL_KEYS {
                assert_ne!(get(locale, key), *key, "{locale:?} is missing {key}");
            }
        }
    }

    #[test]
    fn every_row_names_a_shipped_locale_and_a_declared_key() {
        for (language, key, _) in TABLE {
            assert!(SHIPPED.iter().any(|locale| locale.code() == *language), "{language}");
            assert!(ALL_KEYS.contains(key), "{key}");
        }
        assert_eq!(TABLE.len(), SHIPPED.len() * ALL_KEYS.len());
    }

    #[test]
    fn english_copy_matches_the_oracle_dictionary() {
        let en = Locale::En;
        assert_eq!(get(en, keys::TITLE), "Authorize computer use");
        assert_eq!(
            get(en, keys::PERMISSION_HINT),
            "Manage Accessibility and Screen Recording permissions in System Settings."
        );
        assert_eq!(
            get(en, keys::APPLICATIONS_TITLE),
            "Saved application permissions"
        );
        assert_eq!(get(en, keys::NO_APPS), "No always-allowed or blocked applications.");
        assert_eq!(get(en, keys::REQUEST), "Request permission");
        assert_eq!(get(en, keys::GRANTED), "Allowed");
        assert_eq!(get(en, keys::SETTINGS), "Open System Settings");
        assert_eq!(get(en, keys::SYSTEM_PERMISSIONS), "System permissions");
        assert!(get(en, keys::INTRO).starts_with("Automate actions in apps you choose"));
    }

    #[test]
    fn other_locales_are_transcriptions_not_translations() {
        assert_eq!(get(Locale::Zh, keys::TITLE), "给 Computer Use 授权");
        assert_eq!(get(Locale::Ja, keys::TITLE), "コンピュータ操作を承認");
        assert_eq!(get(Locale::Fr, keys::REQUEST), "Demander l'autorisation");
        assert_eq!(get(Locale::De, keys::GRANTED), "Erlaubt");
    }

    #[test]
    fn every_drag_sentence_has_one_place_for_the_application() {
        for locale in SHIPPED {
            assert_eq!(get(locale, keys::DRAG).matches("{application}").count(), 1, "{locale:?}");
        }
    }

    #[test]
    fn placeholders_interpolate_and_unknown_ones_stay_literal() {
        let copy = get_with(
            Locale::En,
            keys::DRAG,
            &[("application", "DSH")],
        );
        assert_eq!(
            copy,
            "Drag DSH into System Settings, or turn on its switch there."
        );
        assert_eq!(
            get_with(Locale::En, keys::QUERY_FAILED, &[("message", "x")]),
            "Could not check permissions: x"
        );
        assert_eq!(
            get_with(Locale::En, keys::QUERY_FAILED, &[]),
            "Could not check permissions: {message}"
        );
    }

    #[test]
    fn an_unknown_key_renders_as_the_key() {
        assert_eq!(get(Locale::En, "notAKey"), "notAKey");
        assert_eq!(get(Locale::Zh, "notAKey"), "notAKey");
    }
}
