//! The certificate for this Host's encrypted address in the local network.
//!
//! No public authority signs a local address, so this Mac signs its own. The
//! person installs the root on the phone once and turns on trust for it. The
//! root is limited to `.local` names and private addresses, which the phone
//! enforces: even with the root's key nobody can stand in for a website. The
//! keys stay in a folder that only the person's own account can read.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use dsh_host::TlsConfig;
use sha2::{Digest as _, Sha256};

use super::super::phone_door::Network;

const FOLDER: &str = "phone-certificate";
/// Part of macOS.
const PROGRAM: &str = "/usr/bin/openssl";
const TIMEOUT: Duration = Duration::from_secs(10);
const ROOT_DAYS: u32 = 3650;
/// iOS accepts at most 825 days from a root the person installed.
const DAYS: i64 = 397;
const RENEW_DAYS: i64 = 30;
/// The longest common name X.509 allows is 64 characters.
const NAME_LENGTH: usize = 48;

pub(super) struct Certificates {
    folder: PathBuf,
}

impl Certificates {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.join(FOLDER),
        }
    }

    /// The files to serve `network` with. The certificate is made again when the
    /// address or the name changed or it ends soon; phones notice nothing, since
    /// the root stays the same.
    pub async fn files(&self, network: &Network) -> io::Result<TlsConfig> {
        let root = self.root(&network.name).await?;
        let server = self.folder.join("server");
        let now = chrono::Utc::now().timestamp() / 86_400;
        let made_for = format!(
            "{} {} {}",
            network.name,
            network.address,
            hash(&root)
        );
        let known = tokio::fs::read_to_string(server.join("made-for"))
            .await
            .unwrap_or_default();
        let current = known.split_once('\n').is_some_and(|(names, day)| {
            names == made_for && day.trim().parse().is_ok_and(|day: i64| (0..DAYS - RENEW_DAYS).contains(&(now - day)))
        });
        if !current {
            let new = self.new_folder("server").await?;
            self.sign(&new, network).await?;
            tokio::fs::write(new.join("made-for"), format!("{made_for}\n{now}\n")).await?;
            replace(&new, &server).await?;
        }
        let path = |name: &str| server.join(name).to_string_lossy().into_owned();
        Ok(TlsConfig {
            cert_file: path("chain.pem"),
            key_file: path("server.key"),
        })
    }

    /// The root as a profile that iOS installs from Safari, with what it is for
    /// in the person's language.
    pub async fn profile(&self, name: &str, language: &str) -> io::Result<String> {
        let root = self.root(name).await?;
        let digest = Sha256::digest(&root);
        let mut rest = digest.as_slice();
        let mut uuid = || {
            let (bytes, later) = rest.split_at(16);
            rest = later;
            uuid::Uuid::from_slice(bytes).map_err(io::Error::other)
        };
        let (profile, payload) = (uuid()?, uuid()?);
        let id = &hash(&root)[..16];
        let title = title(name);
        let what = description(language);
        let certificate: String = root.lines().filter(|line| !line.starts_with('-')).collect();
        STANDARD.decode(&certificate).map_err(io::Error::other)?;
        Ok(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>PayloadType</key><string>Configuration</string>
<key>PayloadVersion</key><integer>1</integer>
<key>PayloadIdentifier</key><string>dsh.phone.{id}</string>
<key>PayloadUUID</key><string>{profile}</string>
<key>PayloadDisplayName</key><string>{title}</string>
<key>PayloadDescription</key><string>{what}</string>
<key>PayloadContent</key>
<array>
<dict>
<key>PayloadType</key><string>com.apple.security.root</string>
<key>PayloadVersion</key><integer>1</integer>
<key>PayloadIdentifier</key><string>dsh.phone.{id}.root</string>
<key>PayloadUUID</key><string>{payload}</string>
<key>PayloadDisplayName</key><string>{title}</string>
<key>PayloadContent</key><data>{certificate}</data>
</dict>
</array>
</dict>
</plist>
"#
        ))
    }

    /// The root in PEM form, made on first use.
    async fn root(&self, name: &str) -> io::Result<String> {
        let root = self.folder.join("root");
        if let Ok(known) = tokio::fs::read_to_string(root.join("root.pem")).await
            && tokio::fs::try_exists(root.join("root.key")).await?
        {
            return Ok(known);
        }
        let new = self.new_folder("root").await?;
        let settings = format!(
            "[req]\ndistinguished_name = name\nx509_extensions = root\nprompt = no\n\
             [name]\nCN = {}\nO = DSH\n\
             [root]\nbasicConstraints = critical,CA:TRUE,pathlen:0\n\
             keyUsage = critical,keyCertSign\nextendedKeyUsage = serverAuth\n\
             subjectKeyIdentifier = hash\nnameConstraints = critical,@only\n\
             [only]\npermitted;DNS.1 = local\n\
             permitted;IP.1 = 10.0.0.0/255.0.0.0\n\
             permitted;IP.2 = 172.16.0.0/255.240.0.0\n\
             permitted;IP.3 = 192.168.0.0/255.255.0.0\n\
             permitted;IP.4 = 169.254.0.0/255.255.0.0\n",
            title(name)
        );
        tokio::fs::write(new.join("root.cnf"), settings).await?;
        key(&new, "root.key").await?;
        let days = ROOT_DAYS.to_string();
        #[rustfmt::skip]
        run(&new, &["req", "-x509", "-new", "-sha256", "-key", "root.key", "-days", &days,
            "-config", "root.cnf", "-out", "root.pem"]).await?;
        replace(&new, &root).await?;
        tokio::fs::read_to_string(root.join("root.pem")).await
    }

    /// Make a key in `new` and sign it for `network` with the root.
    async fn sign(&self, new: &Path, network: &Network) -> io::Result<()> {
        let root = self.folder.join("root");
        let root_file = |name: &str| root.join(name).to_string_lossy().into_owned();
        let (certificate, root_key) = (root_file("root.pem"), root_file("root.key"));
        // The root does not allow the loopback address, which stands for the
        // local network in checks.
        let address = match network.address.is_loopback() {
            true => String::new(),
            false => format!(",IP:{}", network.address),
        };
        let request = "[req]\ndistinguished_name = name\nprompt = no\n[name]\nCN = DSH\n";
        let limits = format!(
            "basicConstraints = critical,CA:FALSE\nkeyUsage = critical,digitalSignature\n\
             extendedKeyUsage = serverAuth\nauthorityKeyIdentifier = keyid\n\
             subjectAltName = DNS:{}{address}\n",
            network.name
        );
        tokio::fs::write(new.join("server.cnf"), request).await?;
        tokio::fs::write(new.join("limits.cnf"), limits).await?;
        key(new, "server.key").await?;
        #[rustfmt::skip]
        run(new, &["req", "-new", "-sha256", "-key", "server.key", "-config", "server.cnf",
            "-out", "server.csr"]).await?;
        let serial = format!("0x{}", uuid::Uuid::new_v4().simple());
        let days = DAYS.to_string();
        #[rustfmt::skip]
        run(new, &["x509", "-req", "-sha256", "-in", "server.csr", "-CA", &certificate,
            "-CAkey", &root_key, "-set_serial", &serial, "-days", &days,
            "-extfile", "limits.cnf", "-out", "server.pem"]).await?;
        let mut chain = tokio::fs::read(new.join("server.pem")).await?;
        chain.extend(tokio::fs::read(&certificate).await?);
        tokio::fs::write(new.join("chain.pem"), chain).await
    }

    /// An empty folder beside the finished ones, which only this account can open.
    async fn new_folder(&self, name: &str) -> io::Result<PathBuf> {
        let folder = self.folder.join(format!("{name}.new"));
        remove(&folder).await?;
        let mut builder = tokio::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        builder.mode(0o700);
        builder.create(&folder).await?;
        Ok(folder)
    }
}

/// What the phone calls the certificate. The name of a Mac in the local network
/// has letters, digits and hyphens; anything else would end up in the settings
/// file of the program.
pub(super) fn title(name: &str) -> String {
    let name: String = name
        .trim_end_matches(".local")
        .chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || *letter == '-')
        .take(NAME_LENGTH)
        .collect();
    format!("DSH on {name}")
}

fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}

/// Shown by iOS before the profile is installed.
fn description(language: &str) -> &'static str {
    match language.split(['-', '_']).next().unwrap_or_default() {
        "zh" => "让这台手机通过加密连接打开你 Mac 上的 DSH。它只对家庭网络地址有效，对网站无效。",
        "ja" => "この iPhone から Mac の DSH を暗号化接続で開けるようにします。ホームネットワークのアドレスだけで有効で、Webサイトには使えません。",
        "es" => "Permite que este teléfono abra DSH en tu Mac con una conexión cifrada. Solo sirve para direcciones de la red doméstica, nunca para sitios web.",
        "fr" => "Permet à ce téléphone d'ouvrir DSH sur votre Mac par une connexion chiffrée. Il ne vaut que pour les adresses du réseau domestique, jamais pour des sites web.",
        "de" => "Damit öffnet dieses Handy DSH auf deinem Mac über eine verschlüsselte Verbindung. Es gilt nur für Adressen im Heimnetz, nie für Websites.",
        "ru" => "Позволяет этому телефону открывать DSH на вашем Mac по зашифрованному соединению. Действует только для адресов домашней сети, но не для сайтов.",
        "pt" => "Permite que este celular abra o DSH no seu Mac por uma conexão criptografada. Vale só para endereços da rede doméstica, nunca para sites.",
        _ => "Lets this phone open DSH on your Mac over an encrypted connection. It works only for home network addresses, never for websites.",
    }
}

/// Make a private key as `name` in `folder`.
async fn key(folder: &Path, name: &str) -> io::Result<()> {
    #[rustfmt::skip]
    run(folder, &["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:prime256v1",
        "-pkeyopt", "ec_param_enc:named_curve", "-out", name]).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let own = std::fs::Permissions::from_mode(0o600);
        tokio::fs::set_permissions(folder.join(name), own).await?;
    }
    Ok(())
}

async fn run(folder: &Path, arguments: &[&str]) -> io::Result<()> {
    let program = tokio::process::Command::new(PROGRAM)
        .args(arguments)
        .current_dir(folder)
        .env_remove("OPENSSL_CONF")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let done = tokio::time::timeout(TIMEOUT, program).await??;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    Err(io::Error::other(format!(
        "openssl {}: {}",
        arguments[0],
        said.trim()
    )))
}

async fn remove(folder: &Path) -> io::Result<()> {
    match tokio::fs::remove_dir_all(folder).await {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Put the finished folder `new` in the place of `old`.
async fn replace(new: &Path, old: &Path) -> io::Result<()> {
    remove(old).await?;
    tokio::fs::rename(new, old).await
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn network(address: [u8; 4]) -> Network {
        Network {
            address: Ipv4Addr::from(address),
            name: "Anna-s-Mac.local".to_owned(),
            id: "home".to_owned(),
        }
    }

    async fn verify(root: &Path, certificate: &str) -> bool {
        let root = root.to_string_lossy();
        run(Path::new("/"), &["verify", "-CAfile", &root, certificate])
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn a_new_address_gets_a_new_certificate_from_the_same_root() {
        let folder = tempfile::tempdir().unwrap();
        let certificates = Certificates::new(folder.path());
        let root = folder.path().join("phone-certificate/root/root.pem");

        let first = certificates.files(&network([192, 168, 0, 7])).await.unwrap();
        dsh_host::load_tls_server_config(&first).expect("the certificate and its key fit");
        assert!(verify(&root, &first.cert_file).await);
        let made = (std::fs::read(&root).unwrap(), std::fs::read(&first.cert_file).unwrap());

        certificates.files(&network([192, 168, 0, 7])).await.unwrap();
        assert_eq!(made.1, std::fs::read(&first.cert_file).unwrap(), "kept while it fits");

        let second = certificates.files(&network([10, 0, 0, 9])).await.unwrap();
        assert_ne!(made.1, std::fs::read(&second.cert_file).unwrap());
        assert_eq!(made.0, std::fs::read(&root).unwrap());
        assert!(verify(&root, &second.cert_file).await);

        let day = chrono::Utc::now().timestamp() / 86_400 - (DAYS - RENEW_DAYS);
        let made_for = folder.path().join("phone-certificate/server/made-for");
        let known = std::fs::read_to_string(&made_for).unwrap();
        let old = std::fs::read(&second.cert_file).unwrap();
        std::fs::write(&made_for, format!("{}\n{day}\n", known.lines().next().unwrap())).unwrap();
        certificates.files(&network([10, 0, 0, 9])).await.unwrap();
        assert_ne!(old, std::fs::read(&second.cert_file).unwrap(), "renewed in time");
    }

    #[tokio::test]
    async fn the_root_is_worth_nothing_outside_a_home_network() {
        let folder = tempfile::tempdir().unwrap();
        let certificates = Certificates::new(folder.path());
        let root = folder.path().join("phone-certificate/root/root.pem");
        for (name, address, holds) in [
            ("mac.local", [172, 20, 1, 1], true),
            ("mac.example", [192, 168, 0, 7], false),
            ("mac.local", [8, 8, 8, 8], false),
        ] {
            let network = Network { name: name.to_owned(), ..network(address) };
            let files = certificates.files(&network).await.unwrap();
            assert_eq!(verify(&root, &files.cert_file).await, holds, "{name} {address:?}");
        }
    }

    #[tokio::test]
    async fn only_the_own_account_can_read_the_keys() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let files = Certificates::new(folder.path()).files(&network([10, 0, 0, 1])).await.unwrap();
        let own = folder.path().join("phone-certificate");
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&own.join("root")), 0o700);
        assert_eq!(mode(&own.join("server")), 0o700);
        assert_eq!(mode(&own.join("root/root.key")), 0o600);
        assert_eq!(mode(Path::new(&files.key_file)), 0o600);
    }

    #[tokio::test]
    async fn the_profile_holds_the_root_and_says_what_it_is_for() {
        let folder = tempfile::tempdir().unwrap();
        let certificates = Certificates::new(folder.path());
        let profile = certificates.profile("Anna-s-Mac.local", "de-DE").await.unwrap();
        let root = std::fs::read_to_string(folder.path().join("phone-certificate/root/root.pem")).unwrap();
        let line = root.lines().nth(1).unwrap();
        assert!(profile.contains(line) && !profile.contains("BEGIN"));
        assert!(profile.contains("<string>DSH on Anna-s-Mac</string>"));
        assert!(profile.contains("nur für Adressen im Heimnetz"));
        assert_eq!(profile, certificates.profile("Anna-s-Mac.local", "de").await.unwrap());
        assert_eq!(title("a\n[x]\nb=1.local"), "DSH on axb1");
    }
}
