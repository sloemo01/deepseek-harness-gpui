//! "Use on phone": the code a phone scans to sign in, the phones that are
//! signed in, and what a page shows once its own sign-in is gone. The Host's
//! side is `webhost/phones.rs`.

use std::time::Duration;

use dsh_client_ui_primitives::units::u131b::controls::{SegmentedTab, segmented_control};
use dsh_ui_prelude::{
    ActiveTheme, Locale,
    components::truncated,
    hint::{Side, hint},
    icons::icon,
    metrics::radius,
};
use futures::{
    StreamExt as _,
    channel::mpsc::{UnboundedSender, unbounded},
    future::{Either, select},
};
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use serde_json::{Value, json};

use super::{
    Hero,
    cards::{ButtonVariant, button, button_frame},
    codex::figures,
    qr,
    session_menu::local_copy,
};
use crate::transport;

#[cfg(not(target_arch = "wasm32"))]
const API: &str = "/api/phones";
/// Answers 401 once the page is signed out.
const SESSION: &str = "/gpui/session";
/// Where a code can be typed.
const SIGN_IN: &str = "/gpui/phone";
/// How often the open dialog asks for changes.
const ROUND: Duration = Duration::from_secs(2);
/// A code is replaced this long before it ends, so no scan meets an old one.
const RENEW: Duration = Duration::from_secs(30);
/// The square that holds the code, or stands in for it.
const PLATE: f32 = 208.0;
/// Tailscale's own page finds the right download for the computer it is opened on.
const TAILSCALE_DOWNLOAD: &str = "https://tailscale.com/download";

type Copy = &'static [(Locale, &'static str)];

const TITLE: Copy = &[
    (Locale::En, "Use DSH on your phone"),
    (Locale::Zh, "在手机上使用 DSH"),
    (Locale::Ja, "スマートフォンで DSH を使う"),
    (Locale::Es, "Usa DSH en tu teléfono"),
    (Locale::Fr, "Utiliser DSH sur votre téléphone"),
    (Locale::De, "DSH auf dem Handy nutzen"),
    (Locale::Ru, "DSH на телефоне"),
    (Locale::Pt, "Use o DSH no celular"),
];
const LOADING: Copy = &[
    (Locale::En, "Checking the connection to your phone"),
    (Locale::Zh, "正在检查与手机的连接"),
    (Locale::Ja, "スマートフォンとの接続を確認しています"),
    (Locale::Es, "Comprobando la conexión con tu teléfono"),
    (
        Locale::Fr,
        "Vérification de la connexion avec votre téléphone",
    ),
    (Locale::De, "Verbindung zum Handy wird geprüft"),
    (Locale::Ru, "Проверяем связь с телефоном"),
    (Locale::Pt, "Verificando a conexão com o celular"),
];
const READY: Copy = &[
    (
        Locale::En,
        "Scan this code with your phone's camera. Tailscale must be on there too.",
    ),
    (
        Locale::Zh,
        "用手机相机扫描此二维码。手机上也需要打开 Tailscale",
    ),
    (
        Locale::Ja,
        "スマートフォンのカメラでこのコードを読み取ってください。スマートフォンでも Tailscale をオンにしてください。",
    ),
    (
        Locale::Es,
        "Escanea este código con la cámara del teléfono. Tailscale también debe estar activo allí.",
    ),
    (
        Locale::Fr,
        "Scannez ce code avec l’appareil photo du téléphone. Tailscale doit aussi y être activé.",
    ),
    (
        Locale::De,
        "Scannen Sie diesen Code mit der Kamera des Handys. Auch dort muss Tailscale an sein.",
    ),
    (
        Locale::Ru,
        "Отсканируйте код камерой телефона. Tailscale должен быть включён и там.",
    ),
    (
        Locale::Pt,
        "Escaneie este código com a câmera do celular. O Tailscale também precisa estar ativo nele.",
    ),
];
const READY_NETWORK: Copy = &[
    (
        Locale::En,
        "Scan this code with your phone's camera. If this Mac asks about incoming connections, choose Allow.",
    ),
    (
        Locale::Zh,
        "用手机相机扫描此二维码。如果这台 Mac 询问是否接受传入连接，请选择“允许”",
    ),
    (
        Locale::Ja,
        "スマートフォンのカメラでこのコードを読み取ってください。この Mac で受信接続の確認が表示されたら「許可」を選んでください。",
    ),
    (
        Locale::Es,
        "Escanea este código con la cámara del teléfono. Si este Mac pregunta por las conexiones entrantes, elige Permitir.",
    ),
    (
        Locale::Fr,
        "Scannez ce code avec l’appareil photo du téléphone. Si ce Mac vous interroge sur les connexions entrantes, choisissez Autoriser.",
    ),
    (
        Locale::De,
        "Scannen Sie diesen Code mit der Kamera des Handys. Fragt dieser Mac nach eingehenden Verbindungen, wählen Sie Erlauben.",
    ),
    (
        Locale::Ru,
        "Отсканируйте код камерой телефона. Если Mac спросит о входящих подключениях, выберите «Разрешить».",
    ),
    (
        Locale::Pt,
        "Escaneie este código com a câmera do celular. Se este Mac perguntar sobre conexões de entrada, escolha Permitir.",
    ),
];
/// What the person takes on with the local network, shown before it is opened.
const RISK: Copy = &[
    (
        Locale::En,
        "This connection isn't encrypted. Someone on the same Wi-Fi could copy your phone's sign-in and control DSH on this Mac, so use it only at home. Safari on the phone then offers a secure one.",
    ),
    (
        Locale::Zh,
        "此连接未加密。同一 Wi-Fi 上的其他人可能复制手机的登录信息并控制这台 Mac 上的 DSH，请只在家中使用。之后手机上的 Safari 会提供安全连接",
    ),
    (
        Locale::Ja,
        "この接続は暗号化されません。同じ Wi-Fi の誰かがサインイン情報をコピーし、この Mac の DSH を操作するおそれがあります。自宅でのみ使ってください。その後、iPhone の Safari で安全な接続を設定できます。",
    ),
    (
        Locale::Es,
        "Esta conexión no está cifrada. Alguien en la misma Wi-Fi podría copiar la sesión del teléfono y controlar DSH en este Mac. Úsala solo en casa. Después, Safari ofrece una segura en el teléfono.",
    ),
    (
        Locale::Fr,
        "Cette connexion n’est pas chiffrée. Quelqu’un sur le même Wi-Fi pourrait copier la session du téléphone et contrôler DSH sur ce Mac. À n’utiliser que chez vous. Safari en propose ensuite une sécurisée sur le téléphone.",
    ),
    (
        Locale::De,
        "Diese Verbindung ist nicht verschlüsselt. Jemand im selben WLAN könnte die Anmeldung des Handys kopieren und DSH auf diesem Mac steuern. Nur zu Hause nutzen. Safari bietet auf dem Handy danach eine sichere an.",
    ),
    (
        Locale::Ru,
        "Это подключение не зашифровано. Кто-то в той же сети Wi-Fi может скопировать вход телефона и управлять DSH на этом Mac. Используйте только дома. Затем Safari на телефоне предложит защищённое.",
    ),
    (
        Locale::Pt,
        "Esta conexão não é criptografada. Alguém no mesmo Wi-Fi pode copiar o acesso do celular e controlar o DSH neste Mac. Use só em casa. Depois, o Safari no celular oferece uma segura.",
    ),
];
/// An icon on the phone's Home Screen has a sign-in of its own, and the camera
/// opens the browser instead.
const TYPE: Copy = &[
    (Locale::En, "Home Screen icon? Type {code}"),
    (Locale::Zh, "主屏幕图标？请输入 {code}"),
    (Locale::Ja, "ホーム画面のアイコンでは {code} を入力"),
    (Locale::Es, "¿Icono de inicio? Escribe {code}"),
    (Locale::Fr, "Icône d’accueil ? Tapez {code}"),
    (Locale::De, "Home-Bildschirm-Icon? {code} eingeben"),
    (Locale::Ru, "Для экрана «Домой» введите {code}"),
    (Locale::Pt, "Ícone na tela inicial? Digite {code}"),
];
const ENTER: Copy = &[
    (Locale::En, "Enter code"),
    (Locale::Zh, "输入代码"),
    (Locale::Ja, "コードを入力"),
    (Locale::Es, "Introducir código"),
    (Locale::Fr, "Saisir le code"),
    (Locale::De, "Code eingeben"),
    (Locale::Ru, "Ввести код"),
    (Locale::Pt, "Inserir código"),
];
const SHOW: Copy = &[
    (Locale::En, "Show code"),
    (Locale::Zh, "显示二维码"),
    (Locale::Ja, "コードを表示"),
    (Locale::Es, "Mostrar código"),
    (Locale::Fr, "Afficher le code"),
    (Locale::De, "Code anzeigen"),
    (Locale::Ru, "Показать код"),
    (Locale::Pt, "Mostrar código"),
];
const NETWORK: Copy = &[
    (Locale::En, "Same Wi-Fi"),
    (Locale::Zh, "同一 Wi-Fi"),
    (Locale::Ja, "同じ Wi-Fi"),
    (Locale::Es, "Misma Wi-Fi"),
    (Locale::Fr, "Même Wi-Fi"),
    (Locale::De, "Gleiches WLAN"),
    (Locale::Ru, "Та же сеть Wi-Fi"),
    (Locale::Pt, "Mesmo Wi-Fi"),
];
/// A phone that opens the encrypted address of the local network.
const NETWORK_SECURE: Copy = &[
    (Locale::En, "Same Wi-Fi, secure"),
    (Locale::Zh, "同一 Wi-Fi，安全"),
    (Locale::Ja, "同じ Wi-Fi、暗号化"),
    (Locale::Es, "Misma Wi-Fi, segura"),
    (Locale::Fr, "Même Wi-Fi, sécurisé"),
    (Locale::De, "Gleiches WLAN, sicher"),
    (Locale::Ru, "Та же сеть Wi-Fi, защищено"),
    (Locale::Pt, "Mesmo Wi-Fi, seguro"),
];
const ANYWHERE: Copy = &[
    (Locale::En, "Anywhere"),
    (Locale::Zh, "任何地方"),
    (Locale::Ja, "どこからでも"),
    (Locale::Es, "Desde fuera"),
    (Locale::Fr, "Partout"),
    (Locale::De, "Überall"),
    (Locale::Ru, "Откуда угодно"),
    (Locale::Pt, "Qualquer lugar"),
];
const OFFLINE: Copy = &[
    (
        Locale::En,
        "This Mac isn't on a Wi-Fi network. Join the one your phone uses.",
    ),
    (Locale::Zh, "这台 Mac 未连接 Wi-Fi。请连接手机所在的网络"),
    (
        Locale::Ja,
        "この Mac は Wi-Fi に接続していません。スマートフォンと同じネットワークに接続してください。",
    ),
    (
        Locale::Es,
        "Este Mac no está en una red Wi-Fi. Conéctalo a la que usa tu teléfono.",
    ),
    (
        Locale::Fr,
        "Ce Mac n’est pas sur un réseau Wi-Fi. Rejoignez celui de votre téléphone.",
    ),
    (
        Locale::De,
        "Dieser Mac ist in keinem WLAN. Verbinden Sie ihn mit dem Ihres Handys.",
    ),
    (
        Locale::Ru,
        "Этот Mac не в сети Wi-Fi. Подключите его к той же сети, что и телефон.",
    ),
    (
        Locale::Pt,
        "Este Mac não está em uma rede Wi-Fi. Conecte-o à mesma do celular.",
    ),
];
const SHUT: Copy = &[
    (
        Locale::En,
        "DSH can't be reached on this network yet. It keeps trying.",
    ),
    (Locale::Zh, "目前无法通过此网络访问 DSH，正在继续尝试"),
    (
        Locale::Ja,
        "このネットワークからはまだ DSH に接続できません。引き続き試しています。",
    ),
    (
        Locale::Es,
        "Aún no se puede acceder a DSH en esta red. Seguirá intentándolo.",
    ),
    (
        Locale::Fr,
        "DSH n’est pas encore accessible sur ce réseau. Il continue d’essayer.",
    ),
    (
        Locale::De,
        "DSH ist in diesem Netzwerk noch nicht erreichbar. Es versucht es weiter.",
    ),
    (
        Locale::Ru,
        "DSH пока недоступен в этой сети. Попытки продолжаются.",
    ),
    (
        Locale::Pt,
        "O DSH ainda não está acessível nesta rede. Ele continua tentando.",
    ),
];
const OFF: Copy = &[
    (
        Locale::En,
        "Tailscale is off on this Mac. Turn it on in the menu bar and the code appears here.",
    ),
    (
        Locale::Zh,
        "这台 Mac 上的 Tailscale 已关闭。在菜单栏中打开后，二维码会显示在这里",
    ),
    (
        Locale::Ja,
        "この Mac の Tailscale がオフです。メニューバーでオンにすると、ここにコードが表示されます。",
    ),
    (
        Locale::Es,
        "Tailscale está desactivado en este Mac. Actívalo en la barra de menús y el código aparecerá aquí.",
    ),
    (
        Locale::Fr,
        "Tailscale est désactivé sur ce Mac. Activez-le dans la barre des menus et le code s’affichera ici.",
    ),
    (
        Locale::De,
        "Tailscale ist auf diesem Mac aus. Schalten Sie es in der Menüleiste ein, dann erscheint der Code hier.",
    ),
    (
        Locale::Ru,
        "Tailscale на этом Mac выключен. Включите его в строке меню, и код появится здесь.",
    ),
    (
        Locale::Pt,
        "O Tailscale está desativado neste Mac. Ative-o na barra de menus e o código aparecerá aqui.",
    ),
];
const MISSING: Copy = &[
    (Locale::En, "With Tailscale, a free app, your phone reaches this Mac from anywhere."),
    (Locale::Zh, "使用免费应用 Tailscale，手机在任何地方都能连接这台 Mac"),
    (Locale::Ja, "無料アプリの Tailscale を使うと、スマートフォンからどこでもこの Mac に接続できます。"),
    (Locale::Es, "Con Tailscale, una app gratuita, el teléfono llega a este Mac desde cualquier lugar."),
    (Locale::Fr, "Avec Tailscale, une app gratuite, le téléphone rejoint ce Mac de partout."),
    (Locale::De, "Mit Tailscale, einer kostenlosen App, erreicht das Handy diesen Mac von überall."),
    (Locale::Ru, "С бесплатным приложением Tailscale телефон подключается к этому Mac откуда угодно."),
    (Locale::Pt, "Com o Tailscale, um app gratuito, o celular acessa este Mac de qualquer lugar."),
];
const GUIDE: Copy = &[
    (Locale::En, "Setup guide"),
    (Locale::Zh, "设置指南"),
    (Locale::Ja, "設定ガイド"),
    (Locale::Es, "Guía de configuración"),
    (Locale::Fr, "Guide de configuration"),
    (Locale::De, "Einrichtungshilfe"),
    (Locale::Ru, "Как настроить"),
    (Locale::Pt, "Guia de configuração"),
];
const GUIDE_TIP: Copy = &[
    (Locale::En, "Tailscale connects your own devices privately, wherever they are. Click for the steps."),
    (Locale::Zh, "Tailscale 让你自己的设备无论在哪里都能私密相连。点击查看步骤"),
    (Locale::Ja, "Tailscale は、どこにいても自分のデバイスどうしを非公開でつなぎます。クリックすると手順が表示されます。"),
    (Locale::Es, "Tailscale conecta tus propios dispositivos de forma privada, estén donde estén. Haz clic para ver los pasos."),
    (Locale::Fr, "Tailscale relie vos propres appareils en privé, où qu’ils soient. Cliquez pour voir les étapes."),
    (Locale::De, "Tailscale verbindet Ihre eigenen Geräte privat, egal wo sie sind. Klicken Sie für die Schritte."),
    (Locale::Ru, "Tailscale приватно связывает ваши устройства, где бы они ни были. Нажмите, чтобы увидеть шаги."),
    (Locale::Pt, "O Tailscale conecta seus próprios dispositivos de forma privada, onde quer que estejam. Clique para ver os passos."),
];
const BACK: Copy = &[
    (Locale::En, "Back"),
    (Locale::Zh, "返回"),
    (Locale::Ja, "戻る"),
    (Locale::Es, "Volver"),
    (Locale::Fr, "Retour"),
    (Locale::De, "Zurück"),
    (Locale::Ru, "Назад"),
    (Locale::Pt, "Voltar"),
];
const DOWNLOAD: Copy = &[
    (Locale::En, "Download"),
    (Locale::Zh, "下载"),
    (Locale::Ja, "ダウンロード"),
    (Locale::Es, "Descargar"),
    (Locale::Fr, "Télécharger"),
    (Locale::De, "Laden"),
    (Locale::Ru, "Скачать"),
    (Locale::Pt, "Baixar"),
];
const STEP_INSTALL: Copy = &[
    (Locale::En, "Install Tailscale on this Mac"),
    (Locale::Zh, "在这台 Mac 上安装 Tailscale"),
    (Locale::Ja, "この Mac に Tailscale をインストール"),
    (Locale::Es, "Instala Tailscale en este Mac"),
    (Locale::Fr, "Installez Tailscale sur ce Mac"),
    (Locale::De, "Tailscale auf diesem Mac installieren"),
    (Locale::Ru, "Установите Tailscale на этот Mac"),
    (Locale::Pt, "Instale o Tailscale neste Mac"),
];
const STEP_SIGN_IN: Copy = &[
    (Locale::En, "Open it and sign in"),
    (Locale::Zh, "打开并登录"),
    (Locale::Ja, "開いてサインイン"),
    (Locale::Es, "Ábrelo e inicia sesión"),
    (Locale::Fr, "Ouvrez-le et connectez-vous"),
    (Locale::De, "Öffnen und anmelden"),
    (Locale::Ru, "Откройте его и войдите"),
    (Locale::Pt, "Abra-o e entre na sua conta"),
];
const STEP_ADDRESS: Copy = &[
    (Locale::En, "Give DSH an address only your devices can open"),
    (Locale::Zh, "为 DSH 设置只有你的设备能打开的地址"),
    (Locale::Ja, "自分のデバイスだけが開けるアドレスを DSH に設定"),
    (Locale::Es, "Dale a DSH una dirección que solo abran tus dispositivos"),
    (Locale::Fr, "Donnez à DSH une adresse réservée à vos appareils"),
    (Locale::De, "DSH eine Adresse geben, die nur Ihre Geräte öffnen"),
    (Locale::Ru, "Дайте DSH адрес, доступный только вашим устройствам"),
    (Locale::Pt, "Dê ao DSH um endereço que só seus dispositivos abrem"),
];
const STEP_PHONE: Copy = &[
    (Locale::En, "Install it on your phone and use the same account"),
    (Locale::Zh, "在手机上安装并使用同一账户"),
    (Locale::Ja, "スマートフォンにもインストールし、同じアカウントを使用"),
    (Locale::Es, "Instálalo en el teléfono con la misma cuenta"),
    (Locale::Fr, "Installez-le sur le téléphone avec le même compte"),
    (Locale::De, "Auf dem Handy installieren, mit demselben Konto"),
    (Locale::Ru, "Установите его на телефон с тем же аккаунтом"),
    (Locale::Pt, "Instale-o no celular com a mesma conta"),
];
const UNSERVED: Copy = &[
    (Locale::En, "Tailscale is on. DSH still needs an address there, which only devices in your Tailscale network can open."),
    (Locale::Zh, "Tailscale 已打开。DSH 还需要一个地址，只有你的 Tailscale 网络中的设备可以打开"),
    (Locale::Ja, "Tailscale はオンです。DSH にはまだアドレスが必要です。開けるのはあなたの Tailscale ネットワーク内のデバイスだけです。"),
    (Locale::Es, "Tailscale está activo. DSH aún necesita una dirección, que solo podrán abrir los dispositivos de tu red Tailscale."),
    (Locale::Fr, "Tailscale est activé. Il manque une adresse pour DSH, que seuls les appareils de votre réseau Tailscale pourront ouvrir."),
    (Locale::De, "Tailscale ist an. DSH braucht dort noch eine Adresse, die nur Geräte in Ihrem Tailscale-Netzwerk öffnen können."),
    (Locale::Ru, "Tailscale включён. DSH нужен адрес, который смогут открыть только устройства в вашей сети Tailscale."),
    (Locale::Pt, "O Tailscale está ativo. O DSH ainda precisa de um endereço, que só os dispositivos da sua rede Tailscale podem abrir."),
];
const SET_UP: Copy = &[
    (Locale::En, "Set up"),
    (Locale::Zh, "设置"),
    (Locale::Ja, "設定する"),
    (Locale::Es, "Configurar"),
    (Locale::Fr, "Configurer"),
    (Locale::De, "Einrichten"),
    (Locale::Ru, "Настроить"),
    (Locale::Pt, "Configurar"),
];
/// Tailscale's owner has to allow HTTPS addresses before the first one.
const ALLOW: Copy = &[
    (Locale::En, "Tailscale asks you to allow this once. Allow it on its page, then set up again."),
    (Locale::Zh, "Tailscale 需要你先允许一次。请在它的页面上允许，然后再次设置"),
    (Locale::Ja, "Tailscale で一度だけ許可が必要です。そのページで許可してから、もう一度設定してください。"),
    (Locale::Es, "Tailscale te pide permitirlo una vez. Hazlo en su página y vuelve a configurar."),
    (Locale::Fr, "Tailscale demande votre accord une fois. Donnez-le sur sa page, puis configurez à nouveau."),
    (Locale::De, "Tailscale fragt einmal um Erlaubnis. Erlauben Sie es auf der Seite und richten Sie es dann erneut ein."),
    (Locale::Ru, "Tailscale один раз просит разрешение. Разрешите на его странице и настройте снова."),
    (Locale::Pt, "O Tailscale pede sua permissão uma vez. Permita na página dele e configure de novo."),
];
const OPEN_TAILSCALE: Copy = &[
    (Locale::En, "Open Tailscale"),
    (Locale::Zh, "打开 Tailscale"),
    (Locale::Ja, "Tailscale を開く"),
    (Locale::Es, "Abrir Tailscale"),
    (Locale::Fr, "Ouvrir Tailscale"),
    (Locale::De, "Tailscale öffnen"),
    (Locale::Ru, "Открыть Tailscale"),
    (Locale::Pt, "Abrir o Tailscale"),
];
const NOT_SET: Copy = &[
    (Locale::En, "Tailscale didn't accept the address. Try again."),
    (Locale::Zh, "Tailscale 未接受该地址，请重试"),
    (Locale::Ja, "Tailscale がアドレスを受け付けませんでした。もう一度お試しください。"),
    (Locale::Es, "Tailscale no aceptó la dirección. Inténtalo de nuevo."),
    (Locale::Fr, "Tailscale n’a pas accepté l’adresse. Réessayez."),
    (Locale::De, "Tailscale hat die Adresse nicht angenommen. Versuchen Sie es erneut."),
    (Locale::Ru, "Tailscale не принял адрес. Попробуйте ещё раз."),
    (Locale::Pt, "O Tailscale não aceitou o endereço. Tente novamente."),
];
const FAILED: Copy = &[
    (Locale::En, "That didn't work. DSH tries again by itself."),
    (Locale::Zh, "操作未成功，DSH 会自动重试"),
    (
        Locale::Ja,
        "うまくいきませんでした。DSH が自動でもう一度試します。",
    ),
    (
        Locale::Es,
        "No ha funcionado. DSH volverá a intentarlo solo.",
    ),
    (
        Locale::Fr,
        "Cela n’a pas fonctionné. DSH réessaie tout seul.",
    ),
    (
        Locale::De,
        "Das hat nicht geklappt. DSH versucht es von selbst noch einmal.",
    ),
    (Locale::Ru, "Не получилось. DSH повторит попытку сам."),
    (Locale::Pt, "Não funcionou. O DSH tentará de novo sozinho."),
];
const NOT_REMOVED: Copy = &[
    (Locale::En, "Couldn't remove it. Try again."),
    (Locale::Zh, "移除失败，请重试"),
    (Locale::Ja, "削除できませんでした。もう一度お試しください。"),
    (Locale::Es, "No se pudo quitar. Inténtalo de nuevo."),
    (Locale::Fr, "Suppression impossible. Réessayez."),
    (
        Locale::De,
        "Entfernen nicht möglich. Versuchen Sie es erneut.",
    ),
    (Locale::Ru, "Не удалось удалить. Попробуйте ещё раз."),
    (Locale::Pt, "Não foi possível remover. Tente novamente."),
];
const ADDED: Copy = &[
    (
        Locale::En,
        "{name} stays signed in until you remove it here.",
    ),
    (Locale::Zh, "{name} 会保持登录，直到你在这里移除"),
    (
        Locale::Ja,
        "{name} は、ここで削除するまでサインインしたままです。",
    ),
    (
        Locale::Es,
        "{name} mantiene la sesión hasta que lo quites aquí.",
    ),
    (
        Locale::Fr,
        "{name} reste connecté jusqu’à ce que vous le retiriez ici.",
    ),
    (
        Locale::De,
        "{name} bleibt angemeldet, bis Sie es hier entfernen.",
    ),
    (
        Locale::Ru,
        "{name}: вход сохранится, пока вы не удалите его здесь.",
    ),
    (
        Locale::Pt,
        "{name} continua conectado até você remover aqui.",
    ),
];
const ANOTHER: Copy = &[
    (Locale::En, "Add another phone"),
    (Locale::Zh, "添加另一部手机"),
    (Locale::Ja, "別のスマートフォンを追加"),
    (Locale::Es, "Añadir otro teléfono"),
    (Locale::Fr, "Ajouter un autre téléphone"),
    (Locale::De, "Weiteres Handy hinzufügen"),
    (Locale::Ru, "Добавить другой телефон"),
    (Locale::Pt, "Adicionar outro celular"),
];
const PHONES: Copy = &[
    (Locale::En, "Signed in"),
    (Locale::Zh, "已登录"),
    (Locale::Ja, "サインイン済み"),
    (Locale::Es, "Con sesión iniciada"),
    (Locale::Fr, "Connectés"),
    (Locale::De, "Angemeldet"),
    (Locale::Ru, "Вход выполнен"),
    (Locale::Pt, "Conectados"),
];
const REMOVE: Copy = &[
    (Locale::En, "Remove"),
    (Locale::Zh, "移除"),
    (Locale::Ja, "削除"),
    (Locale::Es, "Quitar"),
    (Locale::Fr, "Retirer"),
    (Locale::De, "Entfernen"),
    (Locale::Ru, "Удалить"),
    (Locale::Pt, "Remover"),
];
const PHONE_OUT: Copy = &[
    (Locale::En, "This phone is signed out"),
    (Locale::Zh, "此手机已退出登录"),
    (Locale::Ja, "このスマートフォンはサインアウトしています"),
    (Locale::Es, "Este teléfono no tiene la sesión iniciada"),
    (Locale::Fr, "Ce téléphone est déconnecté"),
    (Locale::De, "Dieses Handy ist abgemeldet"),
    (Locale::Ru, "На этом телефоне выполнен выход"),
    (Locale::Pt, "Este celular está desconectado"),
];
const PHONE_BACK: Copy = &[
    (
        Locale::En,
        "In DSH on your Mac, open the menu at the bottom of the sidebar, choose Use on phone and scan the code.",
    ),
    (
        Locale::Zh,
        "在 Mac 上的 DSH 中，打开侧边栏底部的菜单，选择“在手机上使用”，然后扫描二维码",
    ),
    (
        Locale::Ja,
        "Mac の DSH でサイドバー下部のメニューを開き、「スマートフォンで使う」を選んでコードを読み取ってください。",
    ),
    (
        Locale::Es,
        "En DSH en tu Mac, abre el menú de la parte inferior de la barra lateral, elige Usar en el teléfono y escanea el código.",
    ),
    (
        Locale::Fr,
        "Dans DSH sur votre Mac, ouvrez le menu en bas de la barre latérale, choisissez Utiliser sur le téléphone et scannez le code.",
    ),
    (
        Locale::De,
        "Öffnen Sie in DSH auf dem Mac das Menü unten in der Seitenleiste, wählen Sie Auf dem Handy nutzen und scannen Sie den Code.",
    ),
    (
        Locale::Ru,
        "В DSH на Mac откройте меню внизу боковой панели, выберите «Открыть на телефоне» и отсканируйте код.",
    ),
    (
        Locale::Pt,
        "No DSH do seu Mac, abra o menu na parte inferior da barra lateral, escolha Usar no celular e escaneie o código.",
    ),
];
const BROWSER_OUT: Copy = &[
    (Locale::En, "This page is signed out"),
    (Locale::Zh, "此页面已退出登录"),
    (Locale::Ja, "このページはサインアウトしています"),
    (Locale::Es, "Esta página no tiene la sesión iniciada"),
    (Locale::Fr, "Cette page est déconnectée"),
    (Locale::De, "Diese Seite ist abgemeldet"),
    (Locale::Ru, "На этой странице выполнен выход"),
    (Locale::Pt, "Esta página está desconectada"),
];
const BROWSER_BACK: Copy = &[
    (
        Locale::En,
        "In DSH, open the menu at the bottom of the sidebar and choose Open in browser.",
    ),
    (
        Locale::Zh,
        "在 DSH 中，打开侧边栏底部的菜单，选择“在浏览器中打开”",
    ),
    (
        Locale::Ja,
        "DSH でサイドバー下部のメニューを開き、「ブラウザで開く」を選んでください。",
    ),
    (
        Locale::Es,
        "En DSH, abre el menú de la parte inferior de la barra lateral y elige Abrir en el navegador.",
    ),
    (
        Locale::Fr,
        "Dans DSH, ouvrez le menu en bas de la barre latérale et choisissez Ouvrir dans le navigateur.",
    ),
    (
        Locale::De,
        "Öffnen Sie in DSH das Menü unten in der Seitenleiste und wählen Sie Im Browser öffnen.",
    ),
    (
        Locale::Ru,
        "В DSH откройте меню внизу боковой панели и выберите «Открыть в браузере».",
    ),
    (
        Locale::Pt,
        "No DSH, abra o menu na parte inferior da barra lateral e escolha Abrir no navegador.",
    ),
];

#[derive(Clone, Debug, PartialEq)]
struct Phone {
    id: String,
    name: String,
    /// Seconds since 1970.
    added_at: i64,
    way: Way,
    /// It has opened the encrypted address of the local network.
    secure: bool,
}

/// How a phone reaches this Mac.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// Through the local network, without encryption.
    Network,
    Tailscale,
}

impl Way {
    fn label(self) -> Copy {
        match self {
            Self::Network => NETWORK,
            Self::Tailscale => ANYWHERE,
        }
    }
}

/// The code on show.
struct Code {
    modules: Vec<Vec<bool>>,
    /// The same to type by hand.
    short: String,
    /// Milliseconds since 1970.
    renew_at: f64,
}

/// The open dialog.
pub(super) struct Dialog {
    focus: FocusHandle,
    /// Ends the pause between two questions to the Host.
    wake: UnboundedSender<()>,
    way: Way,
    /// The person has read the risk and asked for the local network.
    open: bool,
    /// What the Host said last (`webhost/phones.rs`, `Reach`); empty before its
    /// first answer.
    state: String,
    /// `None` before the Host's first answer.
    phones: Option<Vec<Phone>>,
    code: Option<Code>,
    /// The phone that signed in while the dialog was open.
    added: Option<String>,
    removing: Option<String>,
    /// Tailscale is being given an address for DSH.
    setting: bool,
    /// The page where Tailscale wants to be allowed that first.
    allow: Option<String>,
    failed: Option<Copy>,
    /// What the Host last said about Tailscale, shown at once on the next visit.
    tailscale: String,
    /// The steps to Tailscale take the place of the square.
    guide: bool,
}

impl Dialog {
    fn new(focus: FocusHandle, wake: UnboundedSender<()>) -> Self {
        Self {
            focus,
            wake,
            way: Way::Network,
            open: false,
            state: String::new(),
            phones: None,
            code: None,
            added: None,
            removing: None,
            setting: false,
            allow: None,
            failed: None,
            tailscale: String::new(),
            guide: false,
        }
    }

    /// The way the Host is asked about. It opens the local network for
    /// `network`, and not for `none`.
    fn asked(&self) -> &'static str {
        match self.way {
            Way::Tailscale => "tailscale",
            Way::Network if self.open => "network",
            Way::Network => "none",
        }
    }

    /// Show another way, or the same one anew.
    fn turn_to(&mut self, way: Way, open: bool) {
        (self.way, self.open) = (way, open);
        self.state = match way {
            Way::Tailscale => self.tailscale.clone(),
            // The Host's answer to `none`.
            Way::Network if !open => "closed".to_owned(),
            Way::Network => String::new(),
        };
        self.guide = false;
        self.code = None;
        self.added = None;
        self.allow = None;
        self.failed = None;
        let _ = self.wake.unbounded_send(());
    }

    /// Take over the Host's answer. A phone that was not there before has
    /// scanned the code, which works once.
    fn apply(&mut self, answer: &Value) {
        self.state = answer["state"].as_str().unwrap_or_default().to_owned();
        if self.way == Way::Tailscale {
            self.tailscale.clone_from(&self.state);
        }
        let phones: Vec<_> = answer["phones"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(phone)
            .collect();
        if let Some(known) = &self.phones
            && let Some(new) = phones
                .iter()
                .find(|phone| known.iter().all(|old| old.id != phone.id))
        {
            self.added = Some(new.name.clone());
            self.code = None;
        }
        self.phones = Some(phones);
        if self.state != "ready" {
            self.code = None;
        }
    }

    fn needs_code(&self, now: f64) -> bool {
        self.state == "ready"
            && self.added.is_none()
            && self.code.as_ref().is_none_or(|code| code.renew_at <= now)
    }

    /// The line under the square.
    fn line(&self) -> Copy {
        match self.state.as_str() {
            _ if self.added.is_some() => ADDED,
            _ if self.failed.is_some() => self.failed.unwrap_or(FAILED),
            "ready" if self.code.is_some() => match self.way {
                Way::Network => READY_NETWORK,
                Way::Tailscale => READY,
            },
            "off" => OFF,
            "missing" => MISSING,
            "unserved" => match self.way {
                Way::Network => SHUT,
                Way::Tailscale if self.allow.is_some() => ALLOW,
                Way::Tailscale => UNSERVED,
            },
            "closed" => RISK,
            "offline" => OFFLINE,
            _ => LOADING,
        }
    }
}

fn phone(row: &Value) -> Option<Phone> {
    Some(Phone {
        id: row["id"].as_str()?.to_owned(),
        name: row["name"].as_str()?.to_owned(),
        added_at: row["addedAt"].as_i64()? / 1000,
        secure: row["secure"] == true,
        way: match row["way"].as_str() {
            Some("network") => Way::Network,
            _ => Way::Tailscale,
        },
    })
}

#[cfg(not(target_arch = "wasm32"))]
async fn ask(request: Value) -> Option<Value> {
    let (status, text) =
        transport::post_bytes(API, "application/json", request.to_string().into_bytes())
            .await
            .ok()?;
    (status == 200)
        .then(|| serde_json::from_str(&text).ok())
        .flatten()
}

/// The Host answers its own window alone.
#[cfg(target_arch = "wasm32")]
async fn ask(_: Value) -> Option<Value> {
    None
}

impl Hero {
    pub(super) fn open_phone_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus);
        let (wake, mut woken) = unbounded();
        self.phone = Some(Dialog::new(focus, wake));
        self.phone_run += 1;
        let run = self.phone_run;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            // One question at a time, so an answer never overtakes a newer one.
            loop {
                let Ok(Some(way)) = this.read_with(cx, |hero, _| hero.asked_way(run)) else {
                    return;
                };
                let answer = ask(json!({ "do": "status", "way": way })).await;
                let needs_code = this.update(cx, |hero, cx| {
                    let now = hero.asked_way(run)?;
                    let dialog = hero.phone.as_mut().filter(|_| now == way)?;
                    match &answer {
                        Some(answer) => {
                            dialog.apply(answer);
                            if dialog.failed == Some(FAILED) {
                                dialog.failed = None;
                            }
                        }
                        None => dialog.failed = Some(FAILED),
                    }
                    cx.notify();
                    Some(dialog.needs_code(crate::platform::date_now()))
                });
                if matches!(needs_code, Ok(Some(true))) {
                    let answer = ask(json!({ "do": "code", "way": way })).await;
                    let open = this.update(cx, |hero, cx| {
                        let now = hero.asked_way(run)?;
                        if let Some(dialog) = hero.phone.as_mut().filter(|_| now == way) {
                            dialog.code = answer.as_ref().and_then(code);
                            dialog.failed = dialog.code.is_none().then_some(FAILED);
                            cx.notify();
                        }
                        Some(())
                    });
                    if !matches!(open, Ok(Some(()))) {
                        // The dialog was closed while the code was made.
                        ask(json!({ "do": "close", "way": "none" })).await;
                        return;
                    }
                }
                let pause = std::pin::pin!(cx.background_executor().timer(ROUND));
                if let Either::Right((None, _)) = select(pause, woken.next()).await {
                    return;
                }
            }
        })
        .detach();
    }

    /// The way the dialog of `run` asks about, while it is open.
    fn asked_way(&self, run: u64) -> Option<&'static str> {
        let dialog = self.phone.as_ref().filter(|_| self.phone_run == run)?;
        Some(dialog.asked())
    }

    fn close_phone_dialog(&mut self, cx: &mut Context<Self>) {
        if self.phone.take().is_none() {
            return;
        }
        self.phone_run += 1;
        cx.notify();
        cx.spawn(async move |_, _| {
            ask(json!({ "do": "close", "way": "none" })).await;
        })
        .detach();
    }

    fn sign_phone_out(&mut self, id: String, cx: &mut Context<Self>) {
        let run = self.phone_run;
        let Some(dialog) = self
            .phone
            .as_mut()
            .filter(|dialog| dialog.removing.is_none())
        else {
            return;
        };
        dialog.removing = Some(id.clone());
        dialog.failed = None;
        let way = dialog.asked();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = ask(json!({ "do": "remove", "id": id, "way": way })).await;
            let _ = this.update(cx, |hero, cx| {
                let Some(dialog) = hero.phone.as_mut().filter(|_| hero.phone_run == run) else {
                    return;
                };
                dialog.removing = None;
                dialog.added = None;
                match &answer {
                    Some(answer) if dialog.asked() == way => dialog.apply(answer),
                    Some(_) => {}
                    None => dialog.failed = Some(NOT_REMOVED),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Have Tailscale serve DSH at an address of its own.
    fn set_phone_address(&mut self, cx: &mut Context<Self>) {
        let run = self.phone_run;
        let Some(dialog) = self.phone.as_mut().filter(|dialog| !dialog.setting) else {
            return;
        };
        dialog.setting = true;
        dialog.allow = None;
        dialog.failed = None;
        let way = dialog.asked();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = ask(json!({ "do": "serve", "way": way })).await;
            let _ = this.update(cx, |hero, cx| {
                let Some(dialog) = hero.phone.as_mut().filter(|_| hero.phone_run == run) else {
                    return;
                };
                dialog.setting = false;
                if dialog.asked() == way {
                    match &answer {
                        Some(answer) => {
                            dialog.apply(answer);
                            dialog.allow = answer["allow"].as_str().map(str::to_owned);
                        }
                        None => dialog.failed = Some(NOT_SET),
                    }
                    let _ = dialog.wake.unbounded_send(());
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn phone_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.phone.as_ref()?;
        super::plugin_bridge::set_modal(true);
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l4);
        let line = local_copy(dialog.line(), cx)
            .replace("{name}", dialog.added.as_deref().unwrap_or_default());
        let failed = dialog.failed.is_some() && dialog.added.is_none();
        let another = dialog.added.as_ref().map(|_| {
            button(
                "phone-another",
                local_copy(ANOTHER, cx),
                ButtonVariant::Outline,
                false,
                cx,
            )
            .on_click(cx.listener(|hero, _, _, cx| {
                if let Some(dialog) = hero.phone.as_mut() {
                    dialog.turn_to(dialog.way, dialog.open);
                }
                cx.notify();
            }))
        });
        let typed = dialog.code.as_ref().map(|code| local_copy(TYPE, cx).replace("{code}", &code.short));
        let words = super::motion::mask(
            // Another text fades in over the last one, in the same place.
            format!("phone-words-{:?}-{}-{}-{failed}", dialog.way, dialog.state, typed.is_some()),
            div()
                .flex()
                .flex_col()
                .items_center()
                .w_full()
                .text_center()
                .text_color(if failed { p.alias_state_error_primary } else { p.alias_label_secondary })
                .children(typed.map(|typed| div().text_color(p.alias_label_primary).child(typed)))
                .child(div().w_full().child(line))
                .children(
                    (dialog.way == Way::Tailscale && !dialog.state.is_empty() && dialog.added.is_none())
                        .then(|| guide_link(GUIDE, cx)),
                )
                .children(another.map(|another| div().pt(px(12.0)).child(another))),
        );
        let owner = cx.weak_entity();
        let ways = segmented_control(
            "phone-way",
            [Way::Network, Way::Tailscale]
                .map(|way| {
                    let value = format!("{way:?}");
                    let id = format!("phone-way-{value}");
                    SegmentedTab::text(value, local_copy(way.label(), cx), id, "phone-dialog")
                })
                .into(),
            &format!("{:?}", dialog.way),
            false,
            super::motion::reduced(),
            std::rc::Rc::new(move |chosen: String, _: &mut Window, cx: &mut gpui::App| {
                let _ = owner.update(cx, |hero, cx| {
                    if let Some(dialog) = hero.phone.as_mut() {
                        let network = chosen == format!("{:?}", Way::Network);
                        let way = if network {
                            Way::Network
                        } else {
                            Way::Tailscale
                        };
                        dialog.turn_to(way, false);
                        cx.notify();
                    }
                });
            }),
        );
        let card =
            div()
                .id("phone-dialog")
                .track_focus(&dialog.focus)
                .flex()
                .flex_col()
                .w(px(380.0))
                .max_w_full()
                .max_h_full()
                .overflow_y_scroll()
                .pt(px(22.0))
                .pb(px(24.0))
                .rounded(px(radius::PANEL))
                .bg(p.alias_bg_layer_2)
                .shadow(shadow)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_key_down(cx.listener(|hero, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        hero.close_phone_dialog(cx);
                    }
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .px(px(24.0))
                        .pb(px(12.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .line_height(px(24.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary)
                                .child(local_copy(TITLE, cx)),
                        )
                        .child(
                            div()
                                .id("phone-close")
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(28.0))
                                .rounded(px(radius::SM))
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                .on_click(cx.listener(|hero, _, _, cx| hero.close_phone_dialog(cx)))
                                .child(
                                    icon("close-outline")
                                        .size(16.0)
                                        .color(p.alias_label_secondary),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(16.0))
                        .px(px(24.0))
                        .child(ways)
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .child(room(cx))
                                .child(if dialog.guide {
                                    super::motion::mask("phone-guide", whole().child(guide(dialog, cx)))
                                } else {
                                    super::motion::mask("phone-stage", whole().child(plate(dialog, cx)).child(words))
                                }),
                        ),
                )
                .children(self.phone_list(dialog, cx));
        Some(
            gpui::deferred(
                div()
                    .id("phone-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.0))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, _, cx| hero.close_phone_dialog(cx)),
                    )
                    .child(super::motion::mask(
                        "phone-mask",
                        div().absolute().inset_0().bg(p.alias_bg_mask_1),
                    ))
                    .child(super::motion::dialog("phone", card)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn phone_list(&self, dialog: &Dialog, cx: &mut Context<Self>) -> Option<AnyElement> {
        let phones = dialog.phones.as_ref().filter(|phones| !phones.is_empty())?;
        let p = cx.theme().palette;
        let rows: Vec<_> =
            phones
                .iter()
                .map(|phone| {
                    let id = phone.id.clone();
                    let since = figures::local(phone.added_at)
                        .map(|at| figures::date(at, super::codex::language(cx)));
                    let way = match phone.secure {
                        true => local_copy(NETWORK_SECURE, cx),
                        false => local_copy(phone.way.label(), cx),
                    };
                    let busy = dialog.removing.is_some();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(40.0))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .items_baseline()
                                .gap(px(8.0))
                                .child(
                                    truncated(SharedString::from(phone.name.clone()))
                                        .text_color(p.alias_label_primary),
                                )
                                .child(
                                    truncated(SharedString::from(match since {
                                        Some(since) => format!("{since} · {way}"),
                                        None => way.to_string(),
                                    }))
                                    .text_size(px(12.0))
                                    .text_color(p.alias_label_tertiary),
                                ),
                        )
                        .child(
                            button_frame(
                                SharedString::from(format!("phone-remove-{id}")),
                                ButtonVariant::DangerOutline,
                                busy,
                                cx,
                            )
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(radius::SM))
                            .text_size(px(13.0))
                            .when(busy, |button| button.opacity(0.4))
                            .when(!busy, |button| {
                                button.cursor_pointer().on_click(cx.listener(
                                    move |hero, _, _, cx| hero.sign_phone_out(id.clone(), cx),
                                ))
                            })
                            .child(local_copy(REMOVE, cx)),
                        )
                })
                .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .mt(px(12.0))
                .mx(px(24.0))
                .pt(px(12.0))
                .border_t(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .text_size(px(14.0))
                .line_height(px(22.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(local_copy(PHONES, cx)),
                )
                .child(
                    div()
                        .id("phone-list")
                        .flex()
                        .flex_col()
                        .max_h(px(160.0))
                        .overflow_y_scroll()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// Ask the Host whether this page is still signed in; only a clear answer counts.
    pub(super) fn check_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !cfg!(target_arch = "wasm32") {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let Ok((status, _)) = transport::http("GET", SESSION).await else {
                return;
            };
            let _ = this.update(cx, |hero, cx| {
                let signed_out = status == 401;
                if hero.signed_out != signed_out {
                    hero.signed_out = signed_out;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Covers a page whose sign-in is gone and says how to get back in.
    pub(super) fn signed_out_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.signed_out {
            return None;
        }
        let p = cx.theme().palette;
        let (title, back) = if crate::platform::touch_device() {
            (PHONE_OUT, PHONE_BACK)
        } else {
            (BROWSER_OUT, BROWSER_BACK)
        };
        let text = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .w(px(320.0))
            .max_w_full()
            .text_center()
            .child(
                icon("remote-connection-outline")
                    .size(32.0)
                    .color(p.alias_label_tertiary),
            )
            .child(
                div()
                    .mt(px(8.0))
                    .text_size(px(18.0))
                    .line_height(px(26.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_primary)
                    .child(local_copy(title, cx)),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(p.alias_label_secondary)
                    .child(local_copy(back, cx)),
            )
            .children(crate::platform::touch_device().then(|| {
                button(
                    "phone-enter-code",
                    local_copy(ENTER, cx),
                    ButtonVariant::Outline,
                    false,
                    cx,
                )
                .mt(px(8.0))
                .on_click(|_, _, _| crate::platform::go_to(SIGN_IN))
            }));
        Some(
            gpui::deferred(
                div()
                    .id("signed-out")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.0))
                    .occlude()
                    .bg(p.alias_bg_base)
                    .child(text),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }
}

fn code(answer: &Value) -> Option<Code> {
    let lifetime = answer["seconds"].as_f64()? - RENEW.as_secs_f64();
    Some(Code {
        modules: qr::encode_qr_modules(answer["url"].as_str()?)?,
        short: answer["short"].as_str()?.to_owned(),
        renew_at: crate::platform::date_now() + lifetime * 1000.0,
    })
}

/// What the switch between the two ways does not change the size of.
fn whole() -> gpui::Div {
    div().absolute().inset_0().flex().flex_col().items_center().gap(px(16.0))
}

/// Takes the height of the square and the longest text under it, and shows nothing.
fn room(cx: &gpui::App) -> impl IntoElement {
    let text = |lines: &[Copy]| {
        let lines = lines.iter().map(|line| div().w_full().child(local_copy(line, cx)));
        div().flex().flex_col().flex_none().w_full().text_center().children(lines)
    };
    // The link to the guide takes one line, as the code to type does.
    let texts = [vec![RISK], vec![TYPE, READY_NETWORK], vec![TYPE, READY, GUIDE], vec![UNSERVED, GUIDE], vec![ALLOW, GUIDE], vec![OFF, GUIDE]];
    div()
        .invisible()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(div().h(px(PLATE)))
        .child(div().flex().w_full().overflow_hidden().children(texts.map(|lines| text(&lines))))
}

/// The underlined words that open the guide and close it.
fn guide_link(label: Copy, cx: &mut Context<Hero>) -> AnyElement {
    let p = cx.theme().palette;
    let opens = label == GUIDE;
    div()
        .id("phone-guide-link")
        .relative()
        .flex_none()
        .underline()
        .cursor_pointer()
        .text_color(p.alias_label_secondary)
        .hover(move |style| style.text_color(p.alias_label_primary))
        .on_click(cx.listener(move |hero, _, _, cx| {
            if let Some(dialog) = hero.phone.as_mut() {
                dialog.guide = opens;
            }
            cx.notify();
        }))
        .child(local_copy(label, cx))
        .children(opens.then(|| hint("phone-guide-tip", local_copy(GUIDE_TIP, cx), Side::Bottom).max_width(260.0)))
        .into_any_element()
}

/// The way to a code through Tailscale. The Host's answers tick the steps off,
/// except what happens on the phone.
fn guide(dialog: &Dialog, cx: &mut Context<Hero>) -> AnyElement {
    let p = cx.theme().palette;
    let done = match dialog.state.as_str() {
        "off" => 1,
        "unserved" => 2,
        "ready" => 3,
        _ => 0,
    };
    let small = |id, label, variant, cx: &mut Context<Hero>| {
        button_frame(id, variant, dialog.setting, cx)
            .h(px(28.0))
            .px(px(10.0))
            .rounded(px(radius::SM))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .child(local_copy(label, cx))
    };
    let action = match done {
        0 => small("phone-guide-download", DOWNLOAD, ButtonVariant::Primary, cx)
            .on_click(|_, _, _| crate::platform::open_url(TAILSCALE_DOWNLOAD))
            .into_any_element(),
        1 => div().into_any_element(),
        2 => match dialog.allow.clone() {
            Some(page) => small("phone-guide-allow", OPEN_TAILSCALE, ButtonVariant::Primary, cx)
                .on_click(cx.listener(move |hero, _, _, cx| {
                    crate::platform::open_url(&page);
                    if let Some(dialog) = hero.phone.as_mut() {
                        dialog.allow = None;
                    }
                    cx.notify();
                }))
                .into_any_element(),
            None => small("phone-guide-set-up", SET_UP, ButtonVariant::Primary, cx)
                .on_click(cx.listener(|hero, _, _, cx| hero.set_phone_address(cx)))
                .into_any_element(),
        },
        _ => small("phone-guide-code", SHOW, ButtonVariant::Primary, cx)
            .on_click(cx.listener(|hero, _, _, cx| {
                if let Some(dialog) = hero.phone.as_mut() {
                    dialog.guide = false;
                }
                cx.notify();
            }))
            .into_any_element(),
    };
    let mut action = Some(action);
    let steps = [STEP_INSTALL, STEP_SIGN_IN, STEP_ADDRESS, STEP_PHONE].into_iter().enumerate().map(|(index, step)| {
        let (over, now) = (index < done, index == done);
        let mark = div().flex().flex_none().items_center().justify_center().size(px(24.0));
        let mark = if over {
            mark.child(icon("check-circle-fill").size(22.0).color(p.alias_state_success_primary))
        } else {
            mark.rounded_full()
                .bg(if now { p.alias_button_primary_fill } else { p.alias_bg_module_platform })
                .text_size(px(12.0))
                .text_color(if now { p.alias_label_primary_foreground } else { p.alias_label_tertiary })
                .child((index + 1).to_string())
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .min_h(px(44.0))
            .child(mark)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(if now { p.alias_label_primary } else { p.alias_label_secondary })
                    .child(local_copy(step, cx)),
            )
            .children(now.then(|| action.take()).flatten())
    }).collect::<Vec<_>>();
    let allow = (done == 2 && dialog.allow.is_some()).then_some(ALLOW);
    let note = dialog.failed.or(allow).map(|note| {
        let ink = if dialog.failed.is_some() { p.alias_state_error_primary } else { p.alias_label_secondary };
        div().w_full().text_color(ink).child(local_copy(note, cx))
    });
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .children(steps)
        .children(note)
        .child(div().flex_1())
        .child(div().flex().flex_none().justify_center().child(guide_link(BACK, cx)))
        .into_any_element()
}

/// The code, or a square of the same size that shows how things stand.
fn plate(dialog: &Dialog, cx: &mut Context<Hero>) -> AnyElement {
    let p = cx.theme().palette;
    let stand_in = |mark: AnyElement| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(PLATE))
            .rounded(px(radius::LG))
            .bg(p.alias_bg_layer_1)
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l4)
            .child(mark)
            .into_any_element()
    };
    if dialog.added.is_some() {
        let mark = icon("check-circle-fill")
            .size(48.0)
            .color(p.alias_state_success_primary);
        return super::motion::dialog("phone-added", stand_in(mark.into_any_element()));
    }
    if let Some(code) = &dialog.code {
        return super::motion::mask(
            "phone-code",
            qr::picture(code.modules.clone(), PLATE, radius::LG),
        );
    }
    let still = !dialog.state.is_empty() && dialog.state != "ready" && !dialog.setting;
    if still || super::motion::reduced() {
        let mark = match dialog.way {
            Way::Network => "wifi-outline",
            Way::Tailscale => "remote-connection-outline",
        };
        let main = |id, label, cx: &mut Context<Hero>| {
            button(id, local_copy(label, cx), ButtonVariant::Primary, false, cx)
        };
        let show = match (dialog.state.as_str(), dialog.way) {
            ("closed", _) => Some(main("phone-show-code", SHOW, cx).on_click(cx.listener(
                |hero, _, _, cx| {
                    if let Some(dialog) = hero.phone.as_mut() {
                        dialog.turn_to(Way::Network, true);
                    }
                    cx.notify();
                },
            ))),
            ("unserved", Way::Tailscale) => Some(match dialog.allow.clone() {
                Some(page) => main("phone-allow", OPEN_TAILSCALE, cx).on_click(cx.listener(
                    move |hero, _, _, cx| {
                        crate::platform::open_url(&page);
                        if let Some(dialog) = hero.phone.as_mut() {
                            dialog.allow = None;
                        }
                        cx.notify();
                    },
                )),
                None => main("phone-set-up", SET_UP, cx)
                    .on_click(cx.listener(|hero, _, _, cx| hero.set_phone_address(cx))),
            }),
            _ => None,
        };
        return stand_in(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(20.0))
                .child(icon(mark).size(40.0).color(p.alias_label_tertiary))
                .children(show)
                .into_any_element(),
        );
    }
    stand_in(super::tool_cards::spinner(
        "phone-wait".to_owned(),
        24.0,
        p.alias_label_tertiary.into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(state: &str, ids: &[&str]) -> Value {
        let phones: Vec<_> = ids
            .iter()
            .map(|id| json!({ "id": id, "name": "iPhone", "addedAt": 1_798_000_000_000_i64 }))
            .collect();
        json!({ "state": state, "phones": phones })
    }

    fn dialog(cx: &mut gpui::TestAppContext, way: Way) -> Dialog {
        let mut dialog = Dialog::new(cx.update(|cx| cx.focus_handle()), unbounded().0);
        dialog.way = way;
        dialog
    }

    #[gpui::test]
    fn the_local_network_is_opened_only_after_the_risk_was_shown(cx: &mut gpui::TestAppContext) {
        let mut dialog = dialog(cx, Way::Network);
        assert_eq!(dialog.asked(), "none");
        dialog.apply(&answer("closed", &[]));
        assert!(dialog.line() == RISK && !dialog.needs_code(0.0));
        dialog.turn_to(Way::Network, true);
        assert_eq!(dialog.asked(), "network");
        dialog.apply(&answer("ready", &[]));
        shown(&mut dialog);
        assert!(dialog.line() == READY_NETWORK);
        dialog.turn_to(Way::Tailscale, false);
        assert!(dialog.asked() == "tailscale" && dialog.code.is_none());
        dialog.turn_to(Way::Network, false);
        assert_eq!(dialog.asked(), "none", "each visit asks again");
        assert!(dialog.line() == RISK, "the text is there at once");
    }

    fn shown(dialog: &mut Dialog) {
        dialog.code = Some(Code {
            modules: Vec::new(),
            short: String::new(),
            renew_at: 100.0,
        });
    }

    #[gpui::test]
    fn a_code_is_shown_only_while_the_address_leads_here(cx: &mut gpui::TestAppContext) {
        let mut dialog = dialog(cx, Way::Tailscale);
        assert!(!dialog.needs_code(0.0) && dialog.line() == LOADING);
        dialog.apply(&answer("off", &["a"]));
        assert!(!dialog.needs_code(0.0) && dialog.line() == OFF);
        dialog.apply(&answer("ready", &["a"]));
        assert!(
            dialog.needs_code(0.0) && dialog.added.is_none(),
            "the phones there before are not new"
        );
        shown(&mut dialog);
        assert!(!dialog.needs_code(99.0) && dialog.needs_code(100.0) && dialog.line() == READY);
        dialog.apply(&answer("off", &["a"]));
        assert!(dialog.code.is_none());
        dialog.turn_to(Way::Network, false);
        dialog.turn_to(Way::Tailscale, false);
        assert!(dialog.line() == OFF, "the last answer stands until the next one");
    }

    #[gpui::test]
    fn an_address_that_is_missing_can_be_set_up(cx: &mut gpui::TestAppContext) {
        let mut dialog = dialog(cx, Way::Tailscale);
        dialog.apply(&answer("unserved", &[]));
        assert!(dialog.line() == UNSERVED && !dialog.needs_code(0.0));
        dialog.allow = Some("https://login.tailscale.com/f/serve".to_owned());
        assert!(dialog.line() == ALLOW);
        dialog.apply(&answer("ready", &[]));
        assert!(dialog.needs_code(0.0));
        dialog.turn_to(Way::Network, false);
        dialog.apply(&answer("unserved", &[]));
        assert!(dialog.line() == SHUT && dialog.allow.is_none());
    }

    #[gpui::test]
    fn a_new_phone_ends_the_code(cx: &mut gpui::TestAppContext) {
        let mut dialog = dialog(cx, Way::Tailscale);
        dialog.apply(&answer("ready", &[]));
        shown(&mut dialog);
        dialog.apply(&answer("ready", &["a"]));
        assert_eq!(dialog.added.as_deref(), Some("iPhone"));
        assert!(dialog.code.is_none() && !dialog.needs_code(0.0) && dialog.line() == ADDED);
        dialog.added = None;
        dialog.apply(&answer("ready", &[]));
        assert!(
            dialog.added.is_none() && dialog.needs_code(0.0),
            "a removed phone is not a new one"
        );
    }

    #[test]
    fn every_text_is_there_in_every_language() {
        let all = [
            TITLE,
            LOADING,
            READY,
            READY_NETWORK,
            RISK,
            SHOW,
            TYPE,
            ENTER,
            NETWORK,
            NETWORK_SECURE,
            ANYWHERE,
            OFFLINE,
            SHUT,
            OFF,
            MISSING,
            GUIDE,
            GUIDE_TIP,
            BACK,
            DOWNLOAD,
            STEP_INSTALL,
            STEP_SIGN_IN,
            STEP_ADDRESS,
            STEP_PHONE,
            UNSERVED,
            SET_UP,
            ALLOW,
            OPEN_TAILSCALE,
            NOT_SET,
            FAILED,
            NOT_REMOVED,
            ADDED,
            ANOTHER,
            PHONES,
            REMOVE,
            PHONE_OUT,
            PHONE_BACK,
            BROWSER_OUT,
            BROWSER_BACK,
        ];
        for table in all {
            assert_eq!(table.len(), 8, "{table:?}");
        }
        assert!(ADDED.iter().all(|(_, text)| text.contains("{name}")));
        assert!(TYPE.iter().all(|(_, text)| text.contains("{code}")));
    }
}
