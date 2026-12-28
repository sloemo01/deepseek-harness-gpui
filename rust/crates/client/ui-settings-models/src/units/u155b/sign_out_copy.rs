//! Texts of the provider sign-out, which the original page does not have, in
//! `Locale::ALL` order.

pub(super) const SIGN_OUT: &[(&str, [&str; 8])] = &[
    (
        "signedIn",
        [
            "Signed in",
            "已登录",
            "ログイン済み",
            "Sesión iniciada",
            "Connecté",
            "Angemeldet",
            "Вход выполнен",
            "Conectado",
        ],
    ),
    (
        "signOut",
        [
            "Sign out",
            "退出登录",
            "ログアウト",
            "Cerrar sesión",
            "Se déconnecter",
            "Abmelden",
            "Выйти",
            "Sair",
        ],
    ),
    (
        "signingOut",
        [
            "Signing out…",
            "正在退出登录…",
            "ログアウト中…",
            "Cerrando sesión…",
            "Déconnexion…",
            "Abmeldung läuft…",
            "Выход…",
            "Saindo…",
        ],
    ),
    (
        "signOutTitle",
        [
            "Sign out of {provider}?",
            "退出 {provider}？",
            "{provider}からログアウトしますか？",
            "¿Cerrar sesión en {provider}?",
            "Se déconnecter de {provider} ?",
            "Von {provider} abmelden?",
            "Выйти из {provider}?",
            "Sair de {provider}?",
        ],
    ),
    (
        "signOutDescription",
        [
            "The saved login is deleted from this computer. To end its access completely, also revoke it in your {provider} account.",
            "此计算机上保存的登录信息将被删除。要完全终止其访问权限，请同时在你的 {provider} 账号中撤销授权。",
            "このコンピューターに保存されたログイン情報が削除されます。アクセスを完全に終了するには、{provider}のアカウントでも取り消してください。",
            "Se eliminará el inicio de sesión guardado en este equipo. Para terminar su acceso por completo, revócalo también en tu cuenta de {provider}.",
            "La connexion enregistrée est supprimée de cet ordinateur. Pour mettre fin à tout accès, révoquez-la aussi dans votre compte {provider}.",
            "Die gespeicherte Anmeldung wird von diesem Computer gelöscht. Um den Zugriff ganz zu beenden, widerrufe sie auch in deinem {provider}-Konto.",
            "Сохраненный вход будет удален с этого компьютера. Чтобы полностью прекратить доступ, отзовите его и в аккаунте {provider}.",
            "O login salvo é excluído deste computador. Para encerrar o acesso por completo, revogue-o também na sua conta {provider}.",
        ],
    ),
];
