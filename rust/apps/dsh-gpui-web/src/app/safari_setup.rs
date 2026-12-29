//! "Set up Safari": two optional steps for DSH's page in Safari.
//!
//! The first installs this Mac's certificate, with which the page of the local
//! network is encrypted and gets the microphone and WebGPU. The Host's side is
//! `webhost/phones/certificate.rs` and `handover.rs`. The second is Safari's own
//! setting that holds pages near 60 pictures a second.
//!
//! A page can read neither setting, so each step is checked by its effect: the
//! encrypted address opens, and pictures come faster.

use std::time::Duration;

use dsh_ui_prelude::{
    ActiveTheme, Locale, components::switch_visual, icons::icon, metrics::radius,
};
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseButton,
    SharedString, Window, div, prelude::*, px,
};
use serde_json::Value;

use super::{
    Hero,
    cards::{ButtonVariant, button},
    session_menu::local_copy,
};
use crate::{platform, transport};

/// Says what the encrypted address needs, and makes a link to it.
const LOCAL: &str = "/gpui/phone/local";
/// The person closed the card on this device.
const CLOSED_KEY: &str = "dsh-safari-setup";
/// The check of an encrypted address this device has opened before.
/// `assets/start.js` goes there with it before the program starts.
const TRUSTED_KEY: &str = "dsh-encrypted-check";
/// The step the person left for the settings, and when. Safari loads every page
/// again after a profile was installed, and may at any time while another app is
/// in front.
const LEFT_KEY: &str = "dsh-safari-left";
/// At the end of the encrypted address when the setup led there, which goes on
/// in that page.
const ARRIVED: &str = "#safari-setup";
/// Asks for that with the link to sign in there. `assets/start.js` adds it too.
const FROM_SETUP: &str = "&setup=1";
/// A page opened later than this has nothing to do with that step.
const LEFT_FOR_MS: f64 = 30.0 * 60.0 * 1000.0;
/// The start is over by then, so measuring disturbs and is disturbed less.
const SETTLE: Duration = Duration::from_millis(2500);
const CHECK_PAUSE: Duration = Duration::from_millis(1500);
const MEASURE_PAUSE: Duration = Duration::from_secs(3);
/// Long enough to read that it worked.
const DONE_PAUSE: Duration = Duration::from_millis(1200);
/// Safari's own name for the setting, the same in every language.
const NEAR_60: &str = "Prefer Page Rendering Updates near 60fps";

type Copy = &'static [(Locale, &'static str)];

/// One text in the order English, Chinese, Japanese, Spanish, French, German,
/// Russian, Portuguese.
macro_rules! copy {
    ($name:ident, $en:literal, $zh:literal, $ja:literal, $es:literal, $fr:literal, $de:literal, $ru:literal, $pt:literal $(,)?) => {
        pub(super) const $name: Copy = &[
            (Locale::En, $en),
            (Locale::Zh, $zh),
            (Locale::Ja, $ja),
            (Locale::Es, $es),
            (Locale::Fr, $fr),
            (Locale::De, $de),
            (Locale::Ru, $ru),
            (Locale::Pt, $pt),
        ];
    };
}

copy!(
    TITLE,
    "Set up Safari",
    "设置 Safari",
    "Safari を設定",
    "Configurar Safari",
    "Configurer Safari",
    "Safari einrichten",
    "Настройка Safari",
    "Configurar o Safari",
);
copy!(
    SET_UP,
    "Set up",
    "设置",
    "設定",
    "Configurar",
    "Configurer",
    "Einrichten",
    "Настроить",
    "Configurar",
);
copy!(
    CARD_BOTH,
    "A secure connection and smoother motion, in two short steps.",
    "两步即可获得安全连接和更流畅的画面",
    "2つの短い手順で、安全な接続となめらかな動きに。",
    "Conexión segura y movimiento más fluido, en dos pasos cortos.",
    "Une connexion sécurisée et des mouvements plus fluides, en deux étapes.",
    "Sichere Verbindung und flüssigere Bewegungen, in zwei kurzen Schritten.",
    "Защищённое соединение и более плавные движения за два коротких шага.",
    "Conexão segura e movimentos mais suaves, em dois passos curtos.",
);
copy!(
    CARD_SECURE,
    "A secure connection, with the microphone and faster graphics.",
    "安全连接，并可使用麦克风和更快的图形",
    "安全な接続で、マイクと高速な描画が使えます。",
    "Una conexión segura, con micrófono y gráficos más rápidos.",
    "Une connexion sécurisée, avec le microphone et un affichage plus rapide.",
    "Eine sichere Verbindung, mit Mikrofon und schnellerer Grafik.",
    "Защищённое соединение, микрофон и более быстрая графика.",
    "Uma conexão segura, com microfone e gráficos mais rápidos.",
);
copy!(
    CARD_MOTION,
    "Smoother motion with one Safari setting.",
    "只需更改一项 Safari 设置，画面更流畅",
    "Safari の設定を1つ変えると、動きがなめらかになります。",
    "Movimiento más fluido con un ajuste de Safari.",
    "Des mouvements plus fluides avec un seul réglage de Safari.",
    "Flüssigere Bewegungen mit einer Safari-Einstellung.",
    "Более плавные движения с одной настройкой Safari.",
    "Movimentos mais suaves com um ajuste do Safari.",
);
copy!(
    SETTINGS_ROW,
    "Secure connection and smoother motion",
    "安全连接和更流畅的画面",
    "安全な接続となめらかな動き",
    "Conexión segura y movimiento más fluido",
    "Connexion sécurisée et mouvements plus fluides",
    "Sichere Verbindung und flüssigere Bewegungen",
    "Защищённое соединение и более плавные движения",
    "Conexão segura e movimentos mais suaves",
);
copy!(
    SECURE,
    "Secure connection",
    "安全连接",
    "安全な接続",
    "Conexión segura",
    "Connexion sécurisée",
    "Sichere Verbindung",
    "Защищённое соединение",
    "Conexão segura",
);
copy!(
    SECURE_WHAT,
    "Encrypts DSH on your Wi-Fi and turns on the microphone and WebGPU.",
    "加密你 Wi-Fi 上的 DSH，并启用麦克风和 WebGPU",
    "Wi-Fi 上の DSH を暗号化し、マイクと WebGPU を使えるようにします。",
    "Cifra DSH en tu Wi-Fi y activa el micrófono y WebGPU.",
    "Chiffre DSH sur votre Wi-Fi et active le microphone et WebGPU.",
    "Verschlüsselt DSH in deinem WLAN und schaltet Mikrofon und WebGPU frei.",
    "Шифрует DSH в вашей сети Wi-Fi и включает микрофон и WebGPU.",
    "Criptografa o DSH no seu Wi-Fi e ativa o microfone e o WebGPU.",
);
copy!(
    SECURE_ON,
    "On. If DSH is on your Home Screen, add it again from this page.",
    "已开启。如果主屏幕上有 DSH，请从此页面重新添加",
    "オンです。ホーム画面に DSH がある場合は、このページから追加し直してください。",
    "Activada. Si tienes DSH en la pantalla de inicio, añádelo otra vez desde esta página.",
    "Activée. Si DSH est sur votre écran d'accueil, ajoutez-le de nouveau depuis cette page.",
    "An. Liegt DSH auf deinem Home-Bildschirm, füge es von dieser Seite neu hinzu.",
    "Включено. Если DSH есть на экране «Домой», добавьте его заново с этой страницы.",
    "Ativada. Se o DSH está na Tela de Início, adicione-o de novo a partir desta página.",
);
copy!(
    SECURE_IN_SAFARI,
    "Open DSH in Safari to set this up.",
    "请在 Safari 中打开 DSH 进行设置",
    "設定するには、Safari で DSH を開いてください。",
    "Abre DSH en Safari para configurarlo.",
    "Ouvrez DSH dans Safari pour le configurer.",
    "Öffne DSH in Safari, um das einzurichten.",
    "Откройте DSH в Safari, чтобы настроить это.",
    "Abra o DSH no Safari para configurar isto.",
);
copy!(
    MOTION,
    "Smoother motion",
    "更流畅的画面",
    "なめらかな動き",
    "Movimiento más fluido",
    "Mouvements plus fluides",
    "Flüssigere Bewegungen",
    "Более плавные движения",
    "Movimentos mais suaves",
);
copy!(
    MOTION_60,
    "Safari shows 60 pictures a second. Newer screens can show 120.",
    "Safari 每秒显示 60 帧，较新的屏幕可以显示 120 帧",
    "Safari は1秒に60枚を表示しています。新しい画面は120枚まで表示できます。",
    "Safari muestra 60 imágenes por segundo. Las pantallas nuevas pueden mostrar 120.",
    "Safari affiche 60 images par seconde. Les écrans récents peuvent en afficher 120.",
    "Safari zeigt 60 Bilder pro Sekunde. Neuere Bildschirme schaffen 120.",
    "Safari показывает 60 кадров в секунду. Новые экраны могут показывать 120.",
    "O Safari mostra 60 quadros por segundo. Telas mais novas podem mostrar 120.",
);
copy!(
    MOTION_LOW,
    "Safari shows 30 pictures a second. Low Power Mode limits it to that.",
    "Safari 每秒显示 30 帧，这是低电量模式的限制",
    "Safari は1秒に30枚を表示しています。低電力モードによる制限です。",
    "Safari muestra 30 imágenes por segundo. El modo de bajo consumo lo limita.",
    "Safari affiche 30 images par seconde. Le mode économie d'énergie le limite.",
    "Safari zeigt 30 Bilder pro Sekunde. Der Stromsparmodus begrenzt es darauf.",
    "Safari показывает 30 кадров в секунду. Так ограничивает режим энергосбережения.",
    "O Safari mostra 30 quadros por segundo. O Modo Pouca Energia limita a isso.",
);
copy!(
    MOTION_ON,
    "On. Safari shows {n} pictures a second.",
    "已开启。Safari 每秒显示 {n} 帧",
    "オンです。Safari は1秒に{n}枚を表示しています。",
    "Activado. Safari muestra {n} imágenes por segundo.",
    "Activé. Safari affiche {n} images par seconde.",
    "An. Safari zeigt {n} Bilder pro Sekunde.",
    "Включено. Safari показывает {n} кадров в секунду.",
    "Ativado. O Safari mostra {n} quadros por segundo.",
);
copy!(
    MEASURING,
    "Measuring…",
    "正在测量…",
    "測定中…",
    "Midiendo…",
    "Mesure en cours…",
    "Wird gemessen …",
    "Измерение…",
    "Medindo…",
);
copy!(
    GRAPHICS,
    "Graphics",
    "图形",
    "描画",
    "Gráficos",
    "Affichage",
    "Grafik",
    "Графика",
    "Gráficos",
);
copy!(
    GRAPHICS_NEW,
    "Drawn with WebGPU. Switch back if something looks wrong.",
    "正在使用 WebGPU 绘制。如果显示异常，请切换回来",
    "WebGPU で描画しています。表示がおかしい場合は元に戻してください。",
    "Se dibuja con WebGPU. Vuelve atrás si algo se ve mal.",
    "Affiché avec WebGPU. Revenez en arrière si quelque chose s'affiche mal.",
    "Wird mit WebGPU gezeichnet. Wechsle zurück, falls etwas falsch aussieht.",
    "Рисуется через WebGPU. Вернитесь назад, если что-то выглядит неправильно.",
    "Desenhado com WebGPU. Volte atrás se algo parecer errado.",
);
copy!(
    GRAPHICS_OLD,
    "Drawn with WebGL. WebGPU needs less power.",
    "正在使用 WebGL 绘制。WebGPU 更省电",
    "WebGL で描画しています。WebGPU のほうが省電力です。",
    "Se dibuja con WebGL. WebGPU consume menos.",
    "Affiché avec WebGL. WebGPU consomme moins.",
    "Wird mit WebGL gezeichnet. WebGPU braucht weniger Strom.",
    "Рисуется через WebGL. WebGPU расходует меньше энергии.",
    "Desenhado com WebGL. O WebGPU gasta menos energia.",
);
copy!(
    USE_WEBGL,
    "Use WebGL",
    "使用 WebGL",
    "WebGL を使う",
    "Usar WebGL",
    "Utiliser WebGL",
    "WebGL nutzen",
    "Включить WebGL",
    "Usar WebGL",
);
copy!(
    USE_WEBGPU,
    "Use WebGPU",
    "使用 WebGPU",
    "WebGPU を使う",
    "Usar WebGPU",
    "Utiliser WebGPU",
    "WebGPU nutzen",
    "Включить WebGPU",
    "Usar WebGPU",
);
copy!(
    DOWNLOAD_TITLE,
    "Get the certificate",
    "获取证书",
    "証明書を入手",
    "Obtén el certificado",
    "Obtenir le certificat",
    "Zertifikat laden",
    "Получите сертификат",
    "Obtenha o certificado",
);
copy!(
    DOWNLOAD_TEXT,
    "With it, your {device} recognizes your Mac and encrypts what they send each other.",
    "有了它，你的 {device} 就能识别你的 Mac，并加密两者之间的数据",
    "これにより {device} が Mac を認識し、やり取りを暗号化します。",
    "Con él, tu {device} reconoce tu Mac y cifra lo que se envían.",
    "Grâce à lui, votre {device} reconnaît votre Mac et chiffre leurs échanges.",
    "Damit erkennt dein {device} deinen Mac und verschlüsselt, was beide senden.",
    "С ним ваш {device} узнаёт ваш Mac и шифрует обмен между ними.",
    "Com ele, o seu {device} reconhece o seu Mac e criptografa o que trocam.",
);
copy!(
    FACT_HOME,
    "Works only for home network addresses, never for websites",
    "只对家庭网络地址有效，对网站无效",
    "ホームネットワークのアドレスだけで有効。Webサイトには使えません",
    "Solo sirve para direcciones de la red doméstica, nunca para sitios web",
    "Ne vaut que pour les adresses du réseau domestique, jamais pour des sites web",
    "Gilt nur für Adressen im Heimnetz, nie für Websites",
    "Действует только для адресов домашней сети, но не для сайтов",
    "Vale só para endereços da rede doméstica, nunca para sites",
);
copy!(
    FACT_KEY,
    "Made on your Mac, and its key stays there",
    "在你的 Mac 上生成，密钥保留在 Mac 上",
    "Mac で作成され、鍵は Mac から出ません",
    "Se crea en tu Mac y su clave se queda allí",
    "Créé sur votre Mac, où sa clé reste",
    "Auf deinem Mac erstellt, der Schlüssel bleibt dort",
    "Создан на вашем Mac, и ключ остаётся там",
    "Criado no seu Mac, e a chave fica nele",
);
copy!(
    FACT_REMOVE,
    "You can remove it any time in Settings",
    "可随时在“设置”中移除",
    "「設定」でいつでも削除できます",
    "Puedes eliminarlo cuando quieras en Ajustes",
    "Vous pouvez le supprimer à tout moment dans Réglages",
    "Du kannst es jederzeit in den Einstellungen entfernen",
    "Его можно в любой момент удалить в Настройках",
    "Você pode removê-lo a qualquer momento em Ajustes",
);
copy!(
    DOWNLOAD_NOTE,
    "Do this on a Wi-Fi you trust, such as at home.",
    "请在可信的 Wi-Fi（例如家中）下操作",
    "自宅など、信頼できる Wi-Fi で行ってください。",
    "Hazlo en una Wi-Fi de confianza, como la de casa.",
    "Faites-le sur un Wi-Fi de confiance, comme chez vous.",
    "Mach das in einem WLAN, dem du vertraust, etwa zu Hause.",
    "Делайте это в сети Wi-Fi, которой доверяете, например дома.",
    "Faça isto em um Wi-Fi de confiança, como o de casa.",
);
copy!(
    DOWNLOAD,
    "Download",
    "下载",
    "ダウンロード",
    "Descargar",
    "Télécharger",
    "Laden",
    "Загрузить",
    "Baixar",
);
copy!(
    INSTALL_TITLE,
    "Install it in Settings",
    "在“设置”中安装",
    "「設定」でインストール",
    "Instálalo en Ajustes",
    "Installez-le dans Réglages",
    "In den Einstellungen installieren",
    "Установите его в Настройках",
    "Instale em Ajustes",
);
copy!(
    INSTALL_TEXT,
    "Tap Allow in Safari. Then open Settings, tap this row, and Install each time it asks.",
    "在 Safari 中轻点“允许”。然后打开“设置”，轻点此行，每次询问时都轻点“安装”",
    "Safari で「許可」をタップします。次に「設定」を開いてこの行をタップし、確認のたびに「インストール」をタップします。",
    "Toca Permitir en Safari. Después abre Ajustes, toca esta fila y luego Instalar cada vez que lo pida.",
    "Touchez Autoriser dans Safari. Ouvrez ensuite Réglages, touchez cette ligne, puis Installer à chaque demande.",
    "Tippe in Safari auf Zulassen. Öffne dann die Einstellungen, tippe auf diese Zeile und bei jeder Frage auf Installieren.",
    "Нажмите «Разрешить» в Safari. Затем откройте Настройки, нажмите эту строку и при каждом запросе «Установить».",
    "Toque em Permitir no Safari. Depois abra Ajustes, toque nesta linha e em Instalar sempre que pedir.",
);
copy!(
    INSTALL_NOTE,
    "It says Not Signed because your Mac made it, not a company.",
    "显示“未签名”，因为它由你的 Mac 生成，而不是某家公司",
    "会社ではなくお使いの Mac が作成したため、「未署名」と表示されます。",
    "Pone que no está firmado porque lo creó tu Mac, no una empresa.",
    "Il est indiqué comme non signé, car votre Mac l'a créé, pas une entreprise.",
    "Dort steht „Nicht signiert“, weil dein Mac es erstellt hat und keine Firma.",
    "Указано, что он не подписан: его создал ваш Mac, а не компания.",
    "Consta como não assinado porque foi criado pelo seu Mac, não por uma empresa.",
);
copy!(
    NEXT,
    "Next",
    "下一步",
    "次へ",
    "Siguiente",
    "Suivant",
    "Weiter",
    "Далее",
    "Avançar",
);
copy!(
    TRUST_TITLE,
    "Turn on trust",
    "启用信任",
    "信頼をオンにする",
    "Activa la confianza",
    "Activer la confiance",
    "Vertrauen einschalten",
    "Включите доверие",
    "Ative a confiança",
);
copy!(
    TRUST_TEXT,
    "In Settings, go here (the last row of About) and turn on the switch:",
    "在“设置”中前往此处（“关于本机”的最后一行）并打开开关：",
    "「設定」でここ（「情報」の一番下）を開き、スイッチをオンにします。",
    "En Ajustes, ve aquí (la última fila de Información) y activa el interruptor:",
    "Dans Réglages, allez ici (dernière ligne d'Informations) et activez l'interrupteur :",
    "Gehe in den Einstellungen hierhin (letzte Zeile von Info) und schalte den Schalter ein:",
    "В Настройках перейдите сюда (последняя строка в «Об этом устройстве») и включите переключатель:",
    "Em Ajustes, vá até aqui (última linha de Sobre) e ative a chave:",
);
copy!(
    TRUST_NOTE,
    "Your {device} warns that others could view your data. It says so for every certificate; this one can't be used for websites.",
    "你的 {device} 会警告他人可能查看你的数据。所有证书都会显示此警告；此证书无法用于网站",
    "{device} は、他の人がデータを見る可能性があると警告します。どの証明書でも表示されますが、この証明書は Webサイトには使えません。",
    "Tu {device} avisa de que otros podrían ver tus datos. Lo dice con cualquier certificado; este no sirve para sitios web.",
    "Votre {device} prévient que d'autres pourraient voir vos données. Il le dit pour tout certificat ; celui-ci ne peut pas servir pour des sites web.",
    "Dein {device} warnt, dass andere deine Daten sehen könnten. Das steht dort bei jedem Zertifikat; dieses gilt nicht für Websites.",
    "Ваш {device} предупредит, что другие смогут видеть ваши данные. Так бывает с любым сертификатом; этот не действует для сайтов.",
    "O seu {device} avisa que outros poderiam ver seus dados. Isso aparece para qualquer certificado; este não serve para sites.",
);
copy!(
    WAITING,
    "DSH notices by itself once it's on",
    "打开后，DSH 会自动检测到",
    "オンになると DSH が自動で検知します",
    "DSH lo detecta solo cuando esté activado",
    "DSH le remarque tout seul une fois activé",
    "DSH merkt von selbst, wenn er an ist",
    "DSH сам заметит, когда он включён",
    "O DSH percebe sozinho quando estiver ativada",
);
copy!(
    DONE_TITLE,
    "Connected securely",
    "已安全连接",
    "安全に接続しました",
    "Conexión segura lista",
    "Connexion sécurisée établie",
    "Sicher verbunden",
    "Защищённое соединение установлено",
    "Conectado com segurança",
);
copy!(
    DONE_TEXT,
    "Opening the secure address…",
    "正在打开安全地址…",
    "安全なアドレスを開いています…",
    "Abriendo la dirección segura…",
    "Ouverture de l'adresse sécurisée…",
    "Die sichere Adresse wird geöffnet …",
    "Открывается защищённый адрес…",
    "Abrindo o endereço seguro…",
);
copy!(
    MOVE_FAILED,
    "DSH couldn't open the secure address.",
    "DSH 无法打开安全地址",
    "DSH は安全なアドレスを開けませんでした。",
    "DSH no pudo abrir la dirección segura.",
    "DSH n'a pas pu ouvrir l'adresse sécurisée.",
    "DSH konnte die sichere Adresse nicht öffnen.",
    "DSH не удалось открыть защищённый адрес.",
    "O DSH não conseguiu abrir o endereço seguro.",
);
copy!(
    AGAIN,
    "Try again",
    "重试",
    "もう一度試す",
    "Reintentar",
    "Réessayer",
    "Erneut versuchen",
    "Повторить",
    "Tentar de novo",
);
copy!(
    MOTION_TITLE,
    "Let Safari go past 60",
    "让 Safari 超过 60 帧",
    "Safari の60枚の上限を外す",
    "Deja que Safari pase de 60",
    "Laisser Safari dépasser 60",
    "Safari über 60 hinaus lassen",
    "Разрешите Safari больше 60",
    "Deixe o Safari passar de 60",
);
copy!(
    MOTION_TEXT,
    "In Settings, go here and turn off the switch:",
    "在“设置”中前往此处并关闭开关：",
    "「設定」でここを開き、スイッチをオフにします。",
    "En Ajustes, ve aquí y desactiva el interruptor:",
    "Dans Réglages, allez ici et désactivez l'interrupteur :",
    "Gehe in den Einstellungen hierhin und schalte den Schalter aus:",
    "В Настройках перейдите сюда и выключите переключатель:",
    "Em Ajustes, vá até aqui e desative a chave:",
);
copy!(
    MOTION_TEXT_MAC,
    "In Safari's menu, go here and turn on:",
    "在 Safari 菜单中前往此处并勾选：",
    "Safari のメニューでここを開き、オンにします。",
    "En el menú de Safari, ve aquí y activa:",
    "Dans le menu de Safari, allez ici et activez :",
    "Gehe in Safaris Menü hierhin und schalte ein:",
    "В меню Safari перейдите сюда и включите:",
    "No menu do Safari, vá até aqui e ative:",
);
copy!(
    MOTION_THEN_MAC,
    "Then turn this off under Feature Flags:",
    "然后在“功能开关”中关闭：",
    "次に「機能フラグ」でこれをオフにします。",
    "Después, en Conmutación de funciones, desactiva:",
    "Puis, dans Drapeaux de fonctionnalité, désactivez :",
    "Schalte dann unter Feature Flags aus:",
    "Затем в «Переключатели функциональности» выключите:",
    "Depois, em Configurações de Recursos, desative:",
);
copy!(
    DEVELOPER,
    "Show features for web developers",
    "显示网页开发者功能",
    "Webデベロッパ用の機能を表示",
    "Mostrar funciones para desarrolladores web",
    "Afficher les fonctionnalités pour les développeurs web",
    "Funktionen für Webentwickler anzeigen",
    "Показывать функции для веб-разработчиков",
    "Mostrar recursos para desenvolvedores web",
);
copy!(
    MOTION_NOTE,
    "It applies to every website and can use more battery.",
    "对所有网站生效，可能会更耗电",
    "すべてのWebサイトに適用され、バッテリーの消費が増えることがあります。",
    "Se aplica a todos los sitios web y puede gastar más batería.",
    "Cela vaut pour tous les sites web et peut consommer plus de batterie.",
    "Das gilt für alle Websites und kann mehr Akku brauchen.",
    "Действует для всех сайтов и может расходовать больше заряда.",
    "Vale para todos os sites e pode gastar mais bateria.",
);
copy!(
    RELOAD,
    "Reload and check",
    "重新加载并检查",
    "再読み込みして確認",
    "Recargar y comprobar",
    "Recharger et vérifier",
    "Neu laden und prüfen",
    "Перезагрузить и проверить",
    "Recarregar e verificar",
);
copy!(
    MOTION_STILL,
    "Still 60. Close Safari completely, open DSH again and check once more. Some screens can't show more.",
    "仍是 60 帧。请完全关闭 Safari，再次打开 DSH 并重新检查。部分屏幕无法显示更多",
    "まだ60枚です。Safari を完全に終了し、DSH を開き直してもう一度確認してください。これ以上表示できない画面もあります。",
    "Sigue en 60. Cierra Safari del todo, abre DSH otra vez y vuelve a comprobar. Algunas pantallas no pueden mostrar más.",
    "Toujours 60. Fermez complètement Safari, rouvrez DSH et vérifiez encore. Certains écrans ne peuvent pas faire plus.",
    "Immer noch 60. Schließe Safari ganz, öffne DSH neu und prüfe noch einmal. Manche Bildschirme können nicht mehr.",
    "Всё ещё 60. Полностью закройте Safari, снова откройте DSH и проверьте ещё раз. Некоторые экраны не могут больше.",
    "Ainda 60. Feche o Safari por completo, abra o DSH de novo e verifique outra vez. Algumas telas não mostram mais.",
);

// Apple's own names of the settings.
copy!(
    IOS_SETTINGS,
    "Settings",
    "设置",
    "設定",
    "Ajustes",
    "Réglages",
    "Einstellungen",
    "Настройки",
    "Ajustes"
);
copy!(
    IOS_DOWNLOADED,
    "Profile Downloaded",
    "已下载描述文件",
    "ダウンロード済みのプロファイル",
    "Perfil descargado",
    "Profil téléchargé",
    "Profil geladen",
    "Профиль загружен",
    "Perfil Baixado",
);
copy!(
    IOS_GENERAL,
    "General",
    "通用",
    "一般",
    "General",
    "Général",
    "Allgemein",
    "Основные",
    "Geral"
);
copy!(
    IOS_ABOUT,
    "About",
    "关于本机",
    "情報",
    "Información",
    "Informations",
    "Info",
    "Об этом устройстве",
    "Sobre"
);
copy!(
    IOS_TRUST,
    "Certificate Trust Settings",
    "证书信任设置",
    "証明書信頼設定",
    "Certificados de confianza",
    "Réglages des certificats",
    "Zertifikatsvertrauenseinstellungen",
    "Доверие сертификатам",
    "Certificados Confiáveis",
);
copy!(
    IOS_APPS,
    "Apps",
    "App",
    "アプリ",
    "Apps",
    "Apps",
    "Apps",
    "Приложения",
    "Apps"
);
copy!(
    ADVANCED,
    "Advanced",
    "高级",
    "詳細",
    "Avanzado",
    "Avancé",
    "Erweitert",
    "Дополнения",
    "Avançado"
);
copy!(
    FLAGS,
    "Feature Flags",
    "功能开关",
    "機能フラグ",
    "Conmutación de funciones",
    "Drapeaux de fonctionnalité",
    "Feature Flags",
    "Переключатели функциональности",
    "Configurações de Recursos",
);
const SAFARI: Copy = &[(Locale::En, "Safari")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Device {
    Phone,
    Tablet,
    Mac,
}

impl Device {
    /// The device if `agent` is Safari. An iPad calls itself a Mac.
    fn of(agent: &str, touch: bool) -> Option<Self> {
        let other = [
            "CriOS",
            "FxiOS",
            "EdgiOS",
            "Chrome/",
            "Chromium/",
            "Edg/",
            "OPR/",
            "Firefox/",
        ];
        if !agent.contains("AppleWebKit") || other.iter().any(|name| agent.contains(name)) {
            return None;
        }
        if agent.contains("iPhone") {
            Some(Self::Phone)
        } else if agent.contains("iPad") || touch && agent.contains("Macintosh") {
            Some(Self::Tablet)
        } else {
            // Apps that show web pages name no version of Safari.
            (agent.contains("Macintosh") && agent.contains("Version/")).then_some(Self::Mac)
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Phone => "iPhone",
            Self::Tablet => "iPad",
            Self::Mac => "Mac",
        }
    }
}

/// The encrypted address of the local network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Secure {
    /// The page did not come over the local network, or the Host has no such address.
    #[default]
    NotOffered,
    Offered {
        /// A WebSocket that opens once this device trusts the certificate.
        check: String,
        certificate: String,
        /// What the device calls the certificate.
        name: String,
    },
    On,
}

impl Secure {
    /// What the Host's answer says.
    fn of(answer: Result<(u16, String), String>) -> Self {
        let Ok((200, body)) = answer else {
            return Self::NotOffered;
        };
        let body: Value = serde_json::from_str(&body).unwrap_or_default();
        let text = |name: &str| body[name].as_str().map(str::to_owned);
        if body["encrypted"] == true {
            return Self::On;
        }
        match (text("check"), text("certificate"), text("name")) {
            (Some(check), Some(certificate), Some(name)) if check.starts_with("wss://") => {
                Self::Offered {
                    check,
                    certificate,
                    name,
                }
            }
            _ => Self::NotOffered,
        }
    }
}

/// How often Safari shows a new picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speed {
    /// Low Power Mode.
    Low,
    Held,
    Free(u32),
}

impl Speed {
    fn of(rate: f64) -> Self {
        match rate {
            ..45.0 => Self::Low,
            ..80.0 => Self::Held,
            100.0.. => Self::Free(120),
            _ => Self::Free(rate.round() as u32),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Overview,
    Download,
    Install,
    Trust,
    /// The address opens; the page goes there.
    Done,
    Motion,
}

struct Dialog {
    focus: FocusHandle,
    page: Page,
    /// The page was loaded again to check Safari's setting.
    reloaded: bool,
    /// The address opened, but the Host gave no link to it.
    failed: bool,
}

#[derive(Default)]
pub(super) struct SafariSetup {
    /// `None` in another browser and in the app's own window.
    device: Option<Device>,
    secure: Secure,
    /// `None` until it was measured.
    speed: Option<Speed>,
    card: bool,
    dialog: Option<Dialog>,
    /// Ends the check of an older dialog.
    run: u64,
}

impl SafariSetup {
    /// The text of the card, if there is something to set up.
    fn offer(&self) -> Option<Copy> {
        let secure = matches!(self.secure, Secure::Offered { .. }) && !platform::home_screen();
        match (secure, self.speed == Some(Speed::Held)) {
            (true, true) => Some(CARD_BOTH),
            (true, false) => Some(CARD_SECURE),
            (false, true) => Some(CARD_MOTION),
            (false, false) => None,
        }
    }

    /// What the settings say the setup is for.
    fn purpose(&self) -> Copy {
        match self.secure {
            Secure::NotOffered => CARD_MOTION,
            Secure::Offered { .. } | Secure::On => SETTINGS_ROW,
        }
    }
}

fn stored(key: &str) -> Option<String> {
    platform::local_storage()?.get_item(key).ok()?
}

fn store(key: &str, value: &str) {
    if let Some(storage) = platform::local_storage() {
        let _ = storage.set_item(key, value);
    }
}

fn forget(key: &str) {
    if let Some(storage) = platform::local_storage() {
        let _ = storage.remove_item(key);
    }
}

/// Where the setup goes on, `now` in milliseconds since 1970.
fn left_at(left: Option<&str>, now: f64) -> Option<Page> {
    let (step, since) = left?.split_once(' ')?;
    let away = now - since.parse::<f64>().ok()?;
    match step {
        _ if !(0.0..LEFT_FOR_MS).contains(&away) => None,
        "trust" => Some(Page::Trust),
        "motion" => Some(Page::Motion),
        _ => None,
    }
}

fn leave_at(step: &str) {
    store(LEFT_KEY, &format!("{step} {}", platform::date_now()));
}

/// The link to the encrypted address. It signs this device in: keep it out of
/// every log.
async fn link() -> Option<String> {
    let (200, body) = transport::http("POST", LOCAL).await.ok()? else {
        return None;
    };
    let body: Value = serde_json::from_str(&body).ok()?;
    let url = body["url"].as_str()?;
    url.starts_with("https://").then(|| url.to_owned())
}

impl Hero {
    /// Look what this page's Safari can still be set up for, and offer it once.
    pub(super) fn begin_safari_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let device = Device::of(&platform::user_agent(), platform::touch_device());
        self.safari_setup.device = device;
        if device.is_none() {
            return;
        }
        let left = left_at(stored(LEFT_KEY).as_deref(), platform::date_now());
        let arrived = platform::take_fragment(ARRIVED);
        cx.spawn_in(window, async move |this, cx| {
            if left != Some(Page::Trust) && !arrived {
                cx.background_executor().timer(SETTLE).await;
            }
            // The steps are those of an iPhone; a Mac keeps certificates elsewhere.
            let secure = match device {
                Some(Device::Mac) => Secure::NotOffered,
                _ => Secure::of(transport::http("GET", LOCAL).await),
            };
            if let Secure::Offered { check, .. } = &secure
                && !platform::home_screen()
                && platform::opens_socket(check).await
            {
                store(TRUSTED_KEY, check);
                if let Some(mut link) = link().await {
                    if left == Some(Page::Trust) {
                        link.push_str(FROM_SETUP);
                    }
                    platform::go_to(&link);
                    return;
                }
            }
            let left = left
                .filter(|page| *page != Page::Trust || matches!(secure, Secure::Offered { .. }));
            let left = left.or(arrived.then_some(Page::Overview));
            // The dialog measures by itself while it is open.
            let speed = match left {
                Some(Page::Trust | Page::Overview) => None,
                _ => platform::frame_rate().await.map(Speed::of),
            };
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.safari_setup.secure = secure;
                hero.safari_setup.speed = speed;
                match left {
                    Some(page) => {
                        hero.open_safari_setup(page, window, cx);
                        if let Some(dialog) = hero.safari_setup.dialog.as_mut() {
                            dialog.reloaded = true;
                        }
                    }
                    None => {
                        forget(LEFT_KEY);
                        hero.safari_setup.card =
                            hero.safari_setup.offer().is_some() && stored(CLOSED_KEY).is_none();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The way back to the setup, in Safari alone.
    pub(super) fn safari_settings_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.safari_setup.device?;
        let label = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .child("Safari"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(cx.theme().palette.alias_label_tertiary)
                    .child(local_copy(self.safari_setup.purpose(), cx)),
            );
        // As "Edit shortcuts" in the section below.
        let open = div()
            .id("safari-settings")
            .debug_selector(|| "safari-settings".into())
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(10.0))
            .bg(cx.theme().palette.alias_bg_module_platform)
            .cursor_pointer()
            .text_size(px(14.0))
            .child(local_copy(SET_UP, cx))
            .on_click(cx.listener(|hero, _, window, cx| {
                hero.open_safari_setup(Page::Overview, window, cx);
            }));
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(24.0))
                .py(px(16.0))
                .child(label)
                .child(open)
                .into_any_element(),
        )
    }

    /// Whether the microphone comes with the first step.
    pub(super) fn offers_secure_connection(&self) -> bool {
        matches!(self.safari_setup.secure, Secure::Offered { .. }) && !platform::home_screen()
    }

    pub(super) fn open_secure_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_safari_setup(Page::Download, window, cx);
    }

    fn open_safari_setup(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.close_safari_card(cx);
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.safari_setup.dialog = Some(Dialog {
            focus,
            page,
            reloaded: false,
            failed: false,
        });
        self.safari_setup.run += 1;
        self.measure_safari(cx);
        if page == Page::Trust {
            self.watch_certificate(cx);
        }
        self.show_safari_page(page, cx);
    }

    fn close_safari_setup(&mut self, cx: &mut Context<Self>) {
        self.safari_setup.dialog = None;
        self.safari_setup.run += 1;
        forget(LEFT_KEY);
        cx.notify();
    }

    /// The card is offered once; the settings keep the way back.
    fn close_safari_card(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.safari_setup.card) {
            store(CLOSED_KEY, "closed");
            cx.notify();
        }
    }

    fn show_safari_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if let Some(dialog) = self.safari_setup.dialog.as_mut() {
            (dialog.page, dialog.failed) = (page, false);
            match page {
                // A page that is loaded again here comes from the installation.
                Page::Install | Page::Trust | Page::Done => leave_at("trust"),
                Page::Motion => leave_at("motion"),
                Page::Overview | Page::Download => forget(LEFT_KEY),
            }
            cx.notify();
        }
    }

    /// Measure where the dialog shows the figure, for as long as it is open.
    fn measure_safari(&mut self, cx: &mut Context<Self>) {
        let run = self.safari_setup.run;
        cx.spawn(async move |this, cx| {
            let shows = |hero: &Self| {
                let page = hero.safari_setup.dialog.as_ref().map(|dialog| dialog.page);
                (hero.safari_setup.run == run)
                    .then_some(matches!(page, Some(Page::Overview | Page::Motion)))
            };
            // The dialog's own motion is over by then.
            cx.background_executor().timer(DONE_PAUSE).await;
            while let Ok(Some(shown)) = this.read_with(cx, |hero, _| shows(hero)) {
                if shown && let Some(rate) = platform::frame_rate().await {
                    let speed = Some(Speed::of(rate));
                    let _ = this.update(cx, |hero, cx| {
                        if hero.safari_setup.speed != speed {
                            hero.safari_setup.speed = speed;
                            cx.notify();
                        }
                    });
                }
                cx.background_executor().timer(MEASURE_PAUSE).await;
            }
        })
        .detach();
    }

    fn download_certificate(&mut self, cx: &mut Context<Self>) {
        let Secure::Offered { certificate, .. } = &self.safari_setup.secure else {
            return;
        };
        let language = super::codex::language(cx);
        platform::go_to(&format!("{certificate}?language={language}"));
        self.show_safari_page(Page::Install, cx);
        self.watch_certificate(cx);
    }

    /// Wait for the certificate to be trusted. Safari stops the page while
    /// Settings is in front, and it goes on after that.
    fn watch_certificate(&mut self, cx: &mut Context<Self>) {
        let Secure::Offered { check, .. } = self.safari_setup.secure.clone() else {
            return;
        };
        self.safari_setup.run += 1;
        self.measure_safari(cx);
        let run = self.safari_setup.run;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK_PAUSE).await;
                let current = this.read_with(cx, |hero, _| hero.safari_setup.run == run);
                if !current.unwrap_or(false) {
                    return;
                }
                if platform::opens_socket(&check).await {
                    break;
                }
            }
            store(TRUSTED_KEY, &check);
            let _ = this.update(cx, |hero, cx| {
                if hero.safari_setup.run == run {
                    hero.go_to_secure_address(cx);
                }
            });
        })
        .detach();
    }

    fn go_to_secure_address(&mut self, cx: &mut Context<Self>) {
        self.show_safari_page(Page::Done, cx);
        let run = self.safari_setup.run;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DONE_PAUSE).await;
            let link = link().await;
            let _ = this.update(cx, |hero, cx| {
                if hero.safari_setup.run != run {
                    return;
                }
                match (link, hero.safari_setup.dialog.as_mut()) {
                    (Some(link), _) => {
                        forget(LEFT_KEY);
                        platform::go_to(&format!("{link}{FROM_SETUP}"));
                    }
                    (None, Some(dialog)) => {
                        dialog.failed = true;
                        cx.notify();
                    }
                    (None, None) => {}
                }
            });
        })
        .detach();
    }

    /// The offer, once: at the top of the page, where it leaves the message box free.
    pub(super) fn safari_card(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // The keyboard leaves too little of the page for the card.
        let typing = self.touch_keyboard.open(window.viewport_size());
        // It would cover the first rows of a sidebar that lies over the page.
        let covering = self.drawer() && self.sidebar_open();
        let text = self.safari_setup.offer().filter(|_| {
            self.safari_setup.card && self.safari_setup.dialog.is_none() && !self.signed_out && !typing && !covering
        })?;
        let glyph = match self.safari_setup.secure {
            Secure::Offered { .. } if !platform::home_screen() => "shield-outline",
            _ => "gauge-outline",
        };
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l2);
        let card = div()
            .id("safari-card")
            .debug_selector(|| "safari-card".into())
            .occlude()
            .flex()
            .items_center()
            .gap(px(12.0))
            .w(px(360.0))
            .max_w_full()
            .p(px(12.0))
            .rounded(px(16.0))
            .bg(p.alias_bg_layer_3)
            .shadow(shadow)
            .child(badge(glyph, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(local_copy(TITLE, cx)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_secondary)
                            .child(local_copy(text, cx)),
                    ),
            )
            .child(
                button(
                    "safari-card-open",
                    local_copy(SET_UP, cx),
                    ButtonVariant::Primary,
                    false,
                    cx,
                )
                .debug_selector(|| "safari-card-open".into())
                .on_click(cx.listener(|hero, _, window, cx| {
                    hero.open_safari_setup(Page::Overview, window, cx);
                })),
            )
            .child(
                close("safari-card-close", cx)
                    .on_click(cx.listener(|hero, _, _, cx| hero.close_safari_card(cx))),
            );
        let seat = div()
            .absolute()
            .flex()
            .justify_center()
            .map(|seat| match self.drawer() {
                true => seat.top(px(60.0)).left(px(12.0)).right(px(12.0)),
                false => seat.top(px(60.0)).right(px(20.0)),
            });
        Some(
            gpui::deferred(seat.child(super::motion::dialog("safari-card", card)))
                .with_priority(1)
                .into_any_element(),
        )
    }

    pub(super) fn safari_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.safari_setup.dialog.as_ref()?;
        super::plugin_bridge::set_modal(true);
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l4);
        let body = match dialog.page {
            Page::Overview => self.safari_overview(cx),
            Page::Download => self.safari_download(cx),
            Page::Install => self.safari_install(cx),
            Page::Trust => self.safari_trust(cx),
            Page::Done => self.safari_done(dialog.failed, cx),
            Page::Motion => self.safari_motion(dialog.reloaded, cx),
        };
        let back = match dialog.page {
            Page::Overview | Page::Done => None,
            Page::Download | Page::Motion => Some(Page::Overview),
            Page::Install => Some(Page::Download),
            Page::Trust => Some(Page::Install),
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .pl(px(if back.is_some() { 14.0 } else { 24.0 }))
            .pr(px(18.0))
            .children(back.map(|page| {
                square("safari-back", "chevron-left-outline", cx)
                    .on_click(cx.listener(move |hero, _, _, cx| hero.show_safari_page(page, cx)))
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_primary)
                    .child(local_copy(TITLE, cx)),
            )
            .child(
                close("safari-close", cx)
                    .on_click(cx.listener(|hero, _, _, cx| hero.close_safari_setup(cx))),
            );
        let card = div()
            .id("safari-dialog")
            .debug_selector(|| "safari-dialog".into())
            .track_focus(&dialog.focus)
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(400.0))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .pt(px(20.0))
            .pb(px(24.0))
            .rounded(px(radius::PANEL))
            .bg(p.alias_bg_layer_2)
            .shadow(shadow)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|hero, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    hero.close_safari_setup(cx);
                }
            }))
            .child(head)
            .child(div().px(px(24.0)).child(body));
        Some(
            gpui::deferred(
                div()
                    .id("safari-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(if self.drawer() { 12.0 } else { 24.0 }))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, _, cx| hero.close_safari_setup(cx)),
                    )
                    .child(super::motion::mask(
                        "safari-mask",
                        div().absolute().inset_0().bg(p.alias_bg_mask_1),
                    ))
                    .child(super::motion::dialog("safari", card)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn safari_overview(&self, cx: &mut Context<Self>) -> AnyElement {
        let setup = &self.safari_setup;
        let set_up = |id: &'static str, page: Page, cx: &mut Context<Self>| {
            button(
                id,
                local_copy(SET_UP, cx),
                ButtonVariant::Outline,
                false,
                cx,
            )
            .debug_selector(move || id.into())
            .h(px(platform::touch_size(32.0)))
            .on_click(cx.listener(move |hero, _, _, cx| hero.show_safari_page(page, cx)))
            .into_any_element()
        };
        let secure = match &setup.secure {
            Secure::NotOffered => None,
            Secure::On => Some((SECURE_ON, tick(cx))),
            Secure::Offered { .. } if platform::home_screen() => {
                Some((SECURE_IN_SAFARI, div().into_any_element()))
            }
            Secure::Offered { .. } => {
                Some((SECURE_WHAT, set_up("safari-secure", Page::Download, cx)))
            }
        };
        let (text, number, end) = match setup.speed {
            None => (MEASURING, 0, div().into_any_element()),
            Some(Speed::Low) => (MOTION_LOW, 0, set_up("safari-motion", Page::Motion, cx)),
            Some(Speed::Held) => (MOTION_60, 0, set_up("safari-motion", Page::Motion, cx)),
            Some(Speed::Free(rate)) => (MOTION_ON, rate, tick(cx)),
        };
        let graphics = platform::webgpu().map(|used| {
            let (text, label) = if used {
                (GRAPHICS_NEW, USE_WEBGL)
            } else {
                (GRAPHICS_OLD, USE_WEBGPU)
            };
            let change = button(
                "safari-graphics",
                local_copy(label, cx),
                ButtonVariant::Outline,
                false,
                cx,
            )
            .h(px(platform::touch_size(32.0)))
            .on_click(move |_, _, _| platform::draw_with_webgpu(!used))
            .into_any_element();
            step("layers-outline", GRAPHICS, local_copy(text, cx), change, cx)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .pt(px(4.0))
            .children(
                secure.map(|(text, end)| {
                    step("shield-outline", SECURE, local_copy(text, cx), end, cx)
                }),
            )
            .child(step(
                "gauge-outline",
                MOTION,
                local_copy(text, cx)
                    .replace("{n}", &number.to_string())
                    .into(),
                end,
                cx,
            ))
            .children(graphics)
            .into_any_element()
    }

    fn device_copy(&self, text: Copy, cx: &gpui::App) -> SharedString {
        let device = self.safari_setup.device.unwrap_or(Device::Phone).name();
        local_copy(text, cx).replace("{device}", device).into()
    }

    fn safari_download(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let facts = [FACT_HOME, FACT_KEY, FACT_REMOVE].map(|fact| {
            div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(
                    div().flex_none().pt(px(3.0)).child(
                        icon("check-outline")
                            .size(14.0)
                            .color(p.alias_label_secondary),
                    ),
                )
                .child(div().flex_1().min_w_0().child(local_copy(fact, cx)))
        });
        let facts = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .children(facts);
        screen(
            Some(0),
            DOWNLOAD_TITLE,
            self.device_copy(DOWNLOAD_TEXT, cx),
            cx,
        )
        .child(facts)
        .child(note(local_copy(DOWNLOAD_NOTE, cx), cx))
        .child(
            wide("safari-download", local_copy(DOWNLOAD, cx), cx)
                .on_click(cx.listener(|hero, _, _, cx| hero.download_certificate(cx))),
        )
        .into_any_element()
    }

    fn safari_install(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let chevron = icon("chevron-right-outline")
            .size(14.0)
            .color(p.alias_label_tertiary);
        screen(Some(1), INSTALL_TITLE, local_copy(INSTALL_TEXT, cx), cx)
            .child(sample(local_copy(IOS_DOWNLOADED, cx), chevron, cx))
            .child(note(local_copy(INSTALL_NOTE, cx), cx))
            .child(
                wide("safari-next", local_copy(NEXT, cx), cx)
                    .on_click(cx.listener(|hero, _, _, cx| hero.show_safari_page(Page::Trust, cx))),
            )
            .into_any_element()
    }

    fn safari_trust(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let name = match &self.safari_setup.secure {
            Secure::Offered { name, .. } => name.clone(),
            _ => "DSH".to_owned(),
        };
        let waiting = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .h(px(platform::touch_size(36.0)))
            .text_size(px(13.0))
            .text_color(p.alias_label_secondary)
            .child(super::tool_cards::spinner(
                "safari-waiting".into(),
                14.0,
                p.alias_label_secondary.into(),
            ))
            .child(local_copy(WAITING, cx));
        screen(Some(2), TRUST_TITLE, local_copy(TRUST_TEXT, cx), cx)
            .child(path(&[IOS_GENERAL, IOS_ABOUT, IOS_TRUST], cx))
            .child(sample(name.into(), switch_visual(true, cx), cx))
            .child(note(self.device_copy(TRUST_NOTE, cx), cx))
            .child(waiting)
            .into_any_element()
    }

    fn safari_done(&self, failed: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let mark = if failed {
            "info-outline"
        } else {
            "check-circle-outline"
        };
        let ink = if failed {
            p.alias_state_error_primary
        } else {
            p.alias_brand_primary
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .py(px(32.0))
            .text_center()
            .child(icon(mark).size(40.0).color(ink))
            .when(!failed, |done| {
                done.child(
                    div()
                        .mt(px(8.0))
                        .text_size(px(16.0))
                        .line_height(px(24.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(local_copy(DONE_TITLE, cx)),
                )
            })
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(p.alias_label_secondary)
                    .child(local_copy(if failed { MOVE_FAILED } else { DONE_TEXT }, cx)),
            )
            .when(failed, |done| {
                done.child(
                    button(
                        "safari-again",
                        local_copy(AGAIN, cx),
                        ButtonVariant::Outline,
                        false,
                        cx,
                    )
                    .mt(px(8.0))
                    .on_click(cx.listener(|hero, _, _, cx| hero.go_to_secure_address(cx))),
                )
            })
            .into_any_element()
    }

    fn safari_motion(&self, reloaded: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let near_60 = sample(NEAR_60.into(), switch_visual(false, cx), cx);
        let steps = if self.safari_setup.device == Some(Device::Mac) {
            screen(None, MOTION_TITLE, local_copy(MOTION_TEXT_MAC, cx), cx)
                .child(path(&[SAFARI, IOS_SETTINGS, ADVANCED], cx))
                .child(sample(
                    local_copy(DEVELOPER, cx),
                    switch_visual(true, cx),
                    cx,
                ))
                .child(plain(local_copy(MOTION_THEN_MAC, cx), cx))
                .child(near_60)
        } else {
            screen(None, MOTION_TITLE, local_copy(MOTION_TEXT, cx), cx)
                .child(path(&[IOS_APPS, SAFARI, ADVANCED, FLAGS], cx))
                .child(near_60)
        };
        let speed = self.safari_setup.speed;
        let result = match speed.filter(|speed| reloaded || matches!(speed, Speed::Free(_))) {
            Some(Speed::Free(rate)) => {
                let text = local_copy(MOTION_ON, cx).replace("{n}", &rate.to_string());
                return screen(None, MOTION, text.into(), cx)
                    .child(
                        div().flex().justify_center().py(px(12.0)).child(
                            icon("check-circle-outline")
                                .size(40.0)
                                .color(p.alias_brand_primary),
                        ),
                    )
                    .into_any_element();
            }
            Some(Speed::Held) => Some(MOTION_STILL),
            Some(Speed::Low) => Some(MOTION_LOW),
            None => None,
        };
        steps
            .child(note(local_copy(result.unwrap_or(MOTION_NOTE), cx), cx))
            .child(
                wide("safari-reload", local_copy(RELOAD, cx), cx).on_click(|_, _, _| {
                    leave_at("motion");
                    platform::reload();
                }),
            )
            .into_any_element()
    }
}

type Hue = gpui::Stateful<gpui::Div>;

/// A square button with only an icon.
fn square(id: &'static str, glyph: &'static str, cx: &gpui::App) -> Hue {
    let p = cx.theme().palette;
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(platform::touch_size(28.0)))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(icon(glyph).size(16.0).color(p.alias_label_secondary))
}

fn close(id: &'static str, cx: &gpui::App) -> Hue {
    square(id, "close-outline", cx)
}

/// The button at the end of a screen.
fn wide(id: &'static str, label: SharedString, cx: &gpui::App) -> Hue {
    button(id, label, ButtonVariant::Primary, false, cx)
        .debug_selector(move || id.into())
        .w_full()
        .h(px(platform::touch_size(36.0)))
}

fn badge(glyph: &'static str, cx: &gpui::App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.0))
        .rounded(px(radius::MD))
        .bg(p.alias_bg_module_platform)
        .child(icon(glyph).size(18.0).color(p.alias_label_primary))
}

fn tick(cx: &gpui::App) -> AnyElement {
    icon("check-circle-outline")
        .size(20.0)
        .color(cx.theme().palette.alias_brand_primary)
        .into_any_element()
}

/// A step of the overview, with what can be done at its end.
fn step(
    glyph: &'static str,
    title: Copy,
    text: SharedString,
    end: AnyElement,
    cx: &gpui::App,
) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(badge(glyph, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .text_color(p.alias_label_primary)
                        .child(local_copy(title, cx)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_secondary)
                        .child(text),
                ),
        )
        .child(div().flex_none().child(end))
}

/// One thing to do: where it stands among the three, its title and a sentence.
fn screen(at: Option<usize>, title: Copy, text: SharedString, cx: &gpui::App) -> gpui::Div {
    let p = cx.theme().palette;
    let dots = at.map(|at| {
        div().flex().gap(px(4.0)).children((0..3).map(move |dot| {
            div()
                .h(px(4.0))
                .w(px(if dot == at { 20.0 } else { 8.0 }))
                .rounded(px(2.0))
                .bg(if dot <= at {
                    p.alias_brand_primary
                } else {
                    p.alias_border_l3
                })
        }))
    });
    div().flex().flex_col().gap(px(14.0)).children(dots).child(
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(18.0))
                    .line_height(px(26.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_primary)
                    .child(local_copy(title, cx)),
            )
            .child(plain(text, cx)),
    )
}

fn plain(text: SharedString, cx: &gpui::App) -> gpui::Div {
    div()
        .text_size(px(14.0))
        .line_height(px(22.0))
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(text)
}

/// The way through the settings.
fn path(names: &[Copy], cx: &gpui::App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(4.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .children(names.iter().enumerate().map(|(index, name)| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .when(index > 0, |part| {
                    part.child(
                        icon("chevron-right-outline")
                            .size(12.0)
                            .color(p.alias_label_tertiary),
                    )
                })
                .child(local_copy(name, cx))
        }))
}

/// A row as the settings show it.
fn sample(label: SharedString, end: impl IntoElement, cx: &gpui::App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .min_h(px(48.0))
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(radius::XL))
        .bg(p.alias_bg_module_platform)
        .text_size(px(14.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .child(div().flex_1().min_w_0().child(label))
        .child(end)
}

fn note(text: SharedString, cx: &gpui::App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_tertiary)
        .child(
            div().flex_none().pt(px(2.0)).child(
                icon("info-outline")
                    .size(14.0)
                    .color(p.alias_label_tertiary),
            ),
        )
        .child(div().flex_1().min_w_0().child(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, Modifiers, Pixels, TestAppContext, VisualTestContext, size};

    const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";
    const MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/";

    #[test]
    fn every_text_has_all_languages_and_its_figures() {
        for table in [
            TITLE,
            SET_UP,
            CARD_BOTH,
            CARD_SECURE,
            CARD_MOTION,
            SETTINGS_ROW,
            SECURE,
            SECURE_WHAT,
            SECURE_ON,
            SECURE_IN_SAFARI,
            MOTION,
            MOTION_60,
            MOTION_LOW,
            MOTION_ON,
            MEASURING,
            GRAPHICS,
            GRAPHICS_NEW,
            GRAPHICS_OLD,
            USE_WEBGL,
            USE_WEBGPU,
            DOWNLOAD_TITLE,
            DOWNLOAD_TEXT,
            FACT_HOME,
            FACT_KEY,
            FACT_REMOVE,
            DOWNLOAD_NOTE,
            DOWNLOAD,
            INSTALL_TITLE,
            INSTALL_TEXT,
            INSTALL_NOTE,
            NEXT,
            TRUST_TITLE,
            TRUST_TEXT,
            TRUST_NOTE,
            WAITING,
            DONE_TITLE,
            DONE_TEXT,
            MOVE_FAILED,
            AGAIN,
            MOTION_TITLE,
            MOTION_TEXT,
            MOTION_TEXT_MAC,
            MOTION_THEN_MAC,
            DEVELOPER,
            MOTION_NOTE,
            RELOAD,
            MOTION_STILL,
            IOS_SETTINGS,
            IOS_DOWNLOADED,
            IOS_GENERAL,
            IOS_ABOUT,
            IOS_TRUST,
            IOS_APPS,
            ADVANCED,
            FLAGS,
        ] {
            assert_eq!(table.len(), 8);
            for part in ["{device}", "{n}"] {
                let with = table.iter().filter(|(_, text)| text.contains(part)).count();
                assert!(with == 0 || with == 8, "{part} in {:?}", table[0]);
            }
        }
    }

    #[test]
    fn only_safari_is_set_up() {
        let phone = |rest: &str| Device::of(&format!("{IPHONE} {rest}"), true);
        assert_eq!(
            phone("Version/26.1 Mobile/15E148 Safari/604.1"),
            Some(Device::Phone)
        );
        assert_eq!(phone(""), Some(Device::Phone), "an icon on the Home Screen");
        assert_eq!(phone("CriOS/143.0 Mobile/15E148 Safari/604.1"), None);
        let safari = format!("{MAC}605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15");
        assert_eq!(Device::of(&safari, false), Some(Device::Mac));
        assert_eq!(Device::of(&safari, true), Some(Device::Tablet));
        let chrome = format!("{MAC}537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36");
        assert_eq!(Device::of(&chrome, false), None);
        assert_eq!(Device::of("", false), None, "the app's own window");
    }

    #[test]
    fn the_hosts_answer_and_the_pictures_decide_what_is_offered() {
        let answer = |status: u16, body: &str| Secure::of(Ok((status, body.to_owned())));
        let offer = r#"{"encrypted":false,"check":"wss://mac.local:3/c","certificate":"/c","name":"DSH on mac"}"#;
        let offered = answer(200, offer);
        assert!(matches!(&offered, Secure::Offered { name, .. } if name == "DSH on mac"));
        assert_eq!(
            answer(200, r#"{"encrypted":true,"check":"wss://a"}"#),
            Secure::On
        );
        assert_eq!(answer(200, &offer.replace("wss", "ws")), Secure::NotOffered);
        // Another Host answers an unknown path with its page.
        assert_eq!(answer(200, "<html></html>"), Secure::NotOffered);
        assert_eq!(answer(403, offer), Secure::NotOffered);
        assert_eq!(Secure::of(Err("no connection".into())), Secure::NotOffered);

        let speeds = [30.0, 58.8, 62.5, 90.0, 118.0].map(Speed::of);
        let free = [Speed::Free(90), Speed::Free(120)];
        assert_eq!(
            speeds,
            [Speed::Low, Speed::Held, Speed::Held, free[0], free[1]]
        );

        let left = |left: &str| left_at(Some(left), 2_000_000.0);
        assert_eq!(left("trust 1000000"), Some(Page::Trust));
        assert_eq!(left("motion 1999999.5"), Some(Page::Motion));
        assert_eq!(
            [
                left("trust 100"),
                left("trust 2000001"),
                left("trust"),
                left("a 1000000")
            ],
            [None; 4]
        );

        let card = |secure: &Secure, speed| {
            let setup = SafariSetup {
                secure: secure.clone(),
                speed,
                ..Default::default()
            };
            setup.offer().map(|text| text[0].1)
        };
        assert_eq!(card(&offered, Some(Speed::Held)), Some(CARD_BOTH[0].1));
        assert_eq!(card(&offered, Some(Speed::Low)), Some(CARD_SECURE[0].1));
        assert_eq!(card(&Secure::On, Some(Speed::Held)), Some(CARD_MOTION[0].1));
        assert_eq!(card(&Secure::On, Some(Speed::Free(120))), None);
        assert_eq!(card(&Secure::NotOffered, None), None);
        assert_eq!(SafariSetup::default().purpose()[0], CARD_MOTION[0]);
    }

    #[gpui::test]
    fn the_card_makes_room_for_the_keyboard(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Light);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        dsh_ui_prelude::touch::set(true);
        chat.update(cx, |hero, _| {
            hero.safari_setup.device = Some(Device::Phone);
            hero.safari_setup.speed = Some(Speed::Held);
            hero.safari_setup.card = true;
        });
        for (height, shown) in [(660.0, true), (380.0, false), (660.0, true)] {
            cx.simulate_resize(size(px(390.0), px(height)));
            cx.run_until_parked();
            let card = chat.update_in(cx, |hero, window, cx| hero.safari_card(window, cx).is_some());
            assert_eq!(card, shown, "a page {height} high");
        }
    }

    #[gpui::test]
    fn the_card_makes_room_for_the_sidebar(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Light);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        dsh_ui_prelude::touch::set(true);
        chat.update(cx, |hero, _| {
            hero.safari_setup.device = Some(Device::Phone);
            hero.safari_setup.speed = Some(Speed::Held);
            hero.safari_setup.card = true;
        });
        // On a tablet the open sidebar has a column of its own.
        for (width, open, shown) in [(390.0, false, true), (390.0, true, false), (1100.0, true, true)] {
            cx.simulate_resize(size(px(width), px(660.0)));
            cx.run_until_parked();
            let card = chat.update_in(cx, |hero, window, cx| {
                hero.sessions.narrow_open = open;
                hero.safari_card(window, cx).is_some()
            });
            assert_eq!(card, shown, "a page {width} wide, sidebar open: {open}");
        }
    }

    #[gpui::test]
    fn the_card_stays_at_the_top_of_the_page(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Light);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        chat.update(cx, |hero, cx| {
            hero.safari_setup.device = Some(Device::Mac);
            hero.safari_setup.speed = Some(Speed::Held);
            hero.safari_setup.card = true;
            cx.notify();
        });
        // The message box of a chat, with Send, fills the lower part of the page.
        for (width, height) in [(1000.0, 600.0), (1280.0, 821.0), (1806.0, 1087.0)] {
            cx.simulate_resize(size(px(width), px(height)));
            cx.run_until_parked();
            let card = cx.debug_bounds("safari-card").expect("the card");
            assert!(card.top() >= px(57.0), "below the header, {width} wide");
            assert!(card.bottom() <= px(height / 3.0), "above the message box, {width} wide");
            assert_eq!(card.right(), px(width - 20.0));
        }
    }

    #[gpui::test]
    fn every_page_fits_a_small_phone_in_every_language(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Light);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        let screen = size(px(320.0), px(568.0));
        cx.simulate_resize(screen);
        cx.run_until_parked();
        let fits = |bounds: Bounds<Pixels>, what: &str| {
            assert!(
                bounds.left() >= px(0.0)
                    && bounds.right() <= screen.width
                    && bounds.top() >= px(0.0)
                    && bounds.bottom() <= screen.height,
                "{what}: {bounds:?}"
            );
        };
        chat.update(cx, |hero, cx| {
            hero.safari_setup.device = Some(Device::Phone);
            hero.safari_setup.speed = Some(Speed::Held);
            hero.safari_setup.secure = Secure::Offered {
                check: "wss://mac.local:3/c".to_owned(),
                certificate: "/c".to_owned(),
                name: "DSH on Annas-MacBook-Pro".to_owned(),
            };
            hero.safari_setup.card = true;
            cx.notify();
        });
        for (locale, _) in TITLE {
            cx.update(|_, cx| dsh_ui_prelude::Catalog::init(cx, *locale));
            chat.update(cx, |hero, cx| {
                hero.safari_setup.card = true;
                cx.notify();
            });
            cx.run_until_parked();
            fits(
                cx.debug_bounds("safari-card").expect("the card"),
                &format!("card {locale:?}"),
            );
            for page in [
                Page::Overview,
                Page::Download,
                Page::Install,
                Page::Trust,
                Page::Done,
                Page::Motion,
            ] {
                chat.update_in(cx, |hero, window, cx| {
                    hero.open_safari_setup(page, window, cx)
                });
                cx.run_until_parked();
                let dialog = cx.debug_bounds("safari-dialog").expect("the dialog");
                fits(dialog, &format!("{page:?} {locale:?}"));
            }
            chat.update(cx, |hero, cx| hero.close_safari_setup(cx));
        }
    }

    #[gpui::test]
    fn the_card_leads_to_the_steps_and_a_press_outside_ends_them(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        cx.simulate_resize(size(px(390.0), px(844.0)));
        cx.run_until_parked();
        let page = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            chat.read_with(cx, |hero, _| {
                hero.safari_setup.dialog.as_ref().map(|open| open.page)
            })
        };
        let press = |name: &'static str, cx: &mut VisualTestContext| {
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(400));
            cx.run_until_parked();
            let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"));
            cx.simulate_click(at.center(), Modifiers::default());
        };
        chat.update(cx, |hero, cx| {
            hero.safari_setup.device = Some(Device::Phone);
            hero.safari_setup.secure = Secure::Offered {
                check: "wss://mac.local:3/c".to_owned(),
                certificate: "/c".to_owned(),
                name: "DSH on mac".to_owned(),
            };
            hero.safari_setup.card = true;
            cx.notify();
        });
        press("safari-card-open", cx);
        assert_eq!(page(cx), Some(Page::Overview));
        assert!(
            !chat.read_with(cx, |hero, _| hero.safari_setup.card),
            "offered once"
        );
        press("safari-secure", cx);
        assert_eq!(page(cx), Some(Page::Download));
        press("safari-download", cx);
        assert_eq!(page(cx), Some(Page::Install));
        press("safari-next", cx);
        assert_eq!(page(cx), Some(Page::Trust));
        press("safari-back", cx);
        assert_eq!(page(cx), Some(Page::Install));
        cx.simulate_click(gpui::point(px(195.0), px(8.0)), Modifiers::default());
        assert_eq!(page(cx), None);
    }
}
