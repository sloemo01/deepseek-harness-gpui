//! `dsh` launcher command-line grammar.
//!
//! Oracle: `apps/cli/src/args.ts`. The launcher parses only its own flags —
//! which profile to boot, the extra `--patch` overlays, and the config dumps —
//! and hands everything after them to the booted tree verbatim. The first
//! token the launcher does not own starts the booted application's arguments,
//! so `dsh --profile web -h` prints the web app's help rather than this one.
//!
//! `dsh <name>` abbreviates `dsh --profile <name>`; `plugin` manages a
//! profile's plugin dependencies by forwarding to pnpm. `desktop-host` is the
//! native shell's private carrier entry, never launcher surface.

use std::path::PathBuf;

/// Launcher usage line, printed with bare invocation errors.
pub const USAGE: &str = "Usage: dsh [--profile] <name> [options] [app-args...]\n       dsh plugin --profile <name> <pnpm-args...>\n       dsh desktop-host [<runtime-dir> <project-dir>]";

/// Help for the private `desktop-host` carrier entry.
pub const DESKTOP_HOST_USAGE: &str = "Usage: dsh desktop-host [<runtime-dir> <project-dir>]";
/// Help for `mcp-server`, which the window's settings give the arguments of.
pub const MCP_SERVER_USAGE: &str = "Usage: dsh mcp-server <socket>";

/// `dsh plugin --help` output; mirrors the oracle subcommand's description.
pub const PLUGIN_HELP: &str = "Usage: dsh plugin --profile <name> <pnpm-args...>\n\nmanage a profile's plugins by forwarding the remaining arguments to pnpm in the profile directory\n\nOptions:\n  -h, --help          show this help\n  --profile <name>    the profile whose plugins to manage (initialized on first use)\n\nArguments:\n  pnpm-args           pnpm arguments, forwarded verbatim (add <pkg>, remove <pkg>, why <pkg>, ...)\n\nDSH-owned commands:\n  allow-version <package@version> --dsh-version <exact> --accept-risk\n                        approve one exact plugin/DSH version pair\n  revoke-version <package@version> --dsh-version <exact>\n                        revoke one exact-version approval\n  version-exemptions    print the profile's exact-version approvals\n";

#[derive(Debug)]
pub enum Command {
    /// `dsh -h` with no profile: the launcher's own help.
    Help,
    /// `dsh plugin -h`: the plugin forwarder's help.
    PluginHelp,
    /// `-V`/`--version` in launcher position.
    Version,
    /// Boot a named profile with the invocation's inner arguments.
    Serve {
        profile: String,
        args: Vec<String>,
        overlays: Vec<PathBuf>,
        from_default_profile: Option<String>,
    },
    /// Print the composed profile tree and exit without booting.
    DumpConfig {
        profile: String,
        default_only: bool,
        overlays: Vec<PathBuf>,
        from_default_profile: Option<String>,
    },
    /// Print declared plugin schemas without mounting the profile.
    DumpConfigSchema {
        profile: String,
        overlays: Vec<PathBuf>,
        from_default_profile: Option<String>,
    },
    /// Host child of the native desktop shell. Packaged launches pass the
    /// immutable runtime directory and the mutable project profile directory.
    DesktopHost {
        runtime_dir: Option<PathBuf>,
        project_dir: Option<PathBuf>,
    },
    /// The program through which Claude Code uses subagents in the open DSH.
    McpServer { socket: PathBuf },
    Plugin {
        profile: String,
        args: Vec<String>,
    },
}

#[derive(Default)]
struct BootFlags {
    profile: Option<String>,
    from_default_profile: Option<String>,
    patches: Vec<PathBuf>,
    dump_config: bool,
    dump_default_config: bool,
    dump_config_schema: bool,
}

fn split_inline(argument: &str) -> (&str, Option<&str>) {
    match argument.split_once('=') {
        Some((flag, value)) => (flag, Some(value)),
        None => (argument, None),
    }
}

/// Read an option's operand, inline (`--flag=value`) or as the next argv token.
/// Oracle commander accepts both spellings for `<...>` options.
fn take_value(
    args: &[String],
    index: &mut usize,
    inline: Option<&str>,
    spelling: &str,
) -> anyhow::Result<String> {
    if let Some(value) = inline {
        return Ok(value.to_owned());
    }
    *index += 1;
    match args.get(*index) {
        Some(value) => Ok(value.clone()),
        None => Err(anyhow::anyhow!("option '{spelling}' argument missing")),
    }
}

fn select_profile(flags: &mut BootFlags, name: String) -> anyhow::Result<()> {
    anyhow::ensure!(flags.profile.is_none(), "select a profile only once");
    flags.profile = Some(name);
    Ok(())
}

/// Resolve a boot or dump invocation from the launcher flags and the leftover
/// inner arguments. Oracle: `resolveBoot` in `apps/cli/src/args.ts`.
fn resolve_boot(flags: BootFlags, inner: Vec<String>) -> anyhow::Result<Command> {
    let profile = flags.profile.clone().unwrap_or_default();
    anyhow::ensure!(!profile.is_empty(), "--profile needs a name");
    anyhow::ensure!(
        !profile.eq_ignore_ascii_case("desktop"),
        "profile \"desktop\" is managed exclusively by the Electron application"
    );
    anyhow::ensure!(
        !flags.patches.iter().any(|p| p.as_os_str().is_empty()),
        "--patch needs a path"
    );
    anyhow::ensure!(
        flags.from_default_profile.as_deref() != Some(""),
        "--from-default-profile needs a name"
    );
    let dumps = usize::from(flags.dump_config)
        + usize::from(flags.dump_default_config)
        + usize::from(flags.dump_config_schema);
    let from_default_profile = flags.from_default_profile;
    if dumps == 0 {
        anyhow::ensure!(
            matches!(profile.as_str(), "web" | "headless"),
            "profile {profile:?} is not supported by the Rust Host yet"
        );
        return Ok(Command::Serve {
            profile,
            args: inner,
            overlays: flags.patches,
            from_default_profile,
        });
    }
    anyhow::ensure!(
        dumps == 1,
        "--dump-config, --dump-default-config, and --dump-config-schema are mutually exclusive"
    );
    if !inner.is_empty() {
        let rendered = inner
            .iter()
            .map(|argument| {
                serde_json::to_string(argument).unwrap_or_else(|_| format!("\"{argument}\""))
            })
            .collect::<Vec<_>>()
            .join(" ");
        anyhow::bail!("config dumps take no app arguments, got {rendered}");
    }
    anyhow::ensure!(
        !(flags.dump_default_config && !flags.patches.is_empty()),
        "--dump-default-config prints the bundle layers and takes no --patch"
    );
    // The Rust Host boots the compositions it can mount natively; the dump is
    // boot-free and therefore honest for every template the composer knows.
    if flags.dump_config_schema {
        return Ok(Command::DumpConfigSchema {
            profile,
            overlays: flags.patches,
            from_default_profile,
        });
    }
    Ok(Command::DumpConfig {
        profile,
        default_only: flags.dump_default_config,
        overlays: flags.patches,
        from_default_profile,
    })
}

fn parse_plugin(args: &[String]) -> anyhow::Result<Command> {
    let mut profile: Option<String> = None;
    let mut index = 1;
    let mut forwarded_start = args.len();
    while index < args.len() {
        let (flag, inline) = split_inline(&args[index]);
        match flag {
            "-h" | "--help" if inline.is_none() => return Ok(Command::PluginHelp),
            "--profile" => {
                anyhow::ensure!(profile.is_none(), "select a profile only once");
                let value = take_value(args, &mut index, inline, "--profile <name>")?;
                profile = Some(value);
            }
            "--" => {
                forwarded_start = index + 1;
                break;
            }
            _ => {
                forwarded_start = index;
                break;
            }
        }
        index += 1;
    }
    let profile = profile
        .ok_or_else(|| anyhow::anyhow!("required option '--profile <name>' not specified"))?;
    anyhow::ensure!(!profile.is_empty(), "--profile needs a name");
    anyhow::ensure!(
        !profile.eq_ignore_ascii_case("desktop"),
        "profile \"desktop\" is managed exclusively by the Electron application"
    );
    let forwarded: Vec<String> = if forwarded_start <= args.len() {
        args[forwarded_start.min(args.len())..].to_vec()
    } else {
        Vec::new()
    };
    anyhow::ensure!(
        !forwarded.is_empty(),
        "plugin needs pnpm arguments to forward (e.g. add <package>)"
    );
    Ok(Command::Plugin {
        profile,
        args: forwarded,
    })
}

/// Parse arguments after the executable name. Oracle: `parseDshArgs`.
pub fn parse(args: impl IntoIterator<Item = String>) -> anyhow::Result<Command> {
    let args: Vec<String> = args.into_iter().collect();

    if args.first().map(String::as_str) == Some("plugin") {
        return parse_plugin(&args);
    }

    if args.first().map(String::as_str) == Some("mcp-server") {
        let [_, socket] = args.as_slice() else {
            anyhow::bail!("{MCP_SERVER_USAGE}");
        };
        return Ok(Command::McpServer { socket: PathBuf::from(socket) });
    }

    if args.first().map(String::as_str) == Some("desktop-host") {
        let positional = &args[1..];
        anyhow::ensure!(
            positional.len() == 0 || positional.len() == 2,
            "{DESKTOP_HOST_USAGE}"
        );
        return Ok(Command::DesktopHost {
            runtime_dir: positional.first().map(PathBuf::from),
            project_dir: positional.get(1).map(PathBuf::from),
        });
    }

    let mut flags = BootFlags::default();
    let mut index = 0;

    // Profile shorthand expansion: `dsh web ...` is exactly `--profile web`.
    if let Some(first) = args.first()
        && !first.starts_with('-')
    {
        flags.profile = Some(first.clone());
        index += 1;
    }

    let mut inner: Vec<String> = Vec::new();
    while index < args.len() {
        let (flag, inline) = split_inline(&args[index]);
        match flag {
            "--profile" => {
                let value = take_value(&args, &mut index, inline, "--profile <name>")?;
                select_profile(&mut flags, value)?;
            }
            "--from-default-profile" => {
                flags.from_default_profile = Some(take_value(
                    &args,
                    &mut index,
                    inline,
                    "--from-default-profile <name>",
                )?);
            }
            "--patch" => {
                let value = take_value(&args, &mut index, inline, "--patch <path>")?;
                flags.patches.push(PathBuf::from(value));
            }
            "--dump-config" if inline.is_none() => flags.dump_config = true,
            "--dump-config-schema" if inline.is_none() => flags.dump_config_schema = true,
            "--dump-default-config" if inline.is_none() => flags.dump_default_config = true,
            "-V" | "--version" if inline.is_none() => return Ok(Command::Version),
            "--" => {
                inner.extend_from_slice(&args[index + 1..]);
                break;
            }
            _ => {
                inner.extend_from_slice(&args[index..]);
                break;
            }
        }
        index += 1;
    }

    if flags.profile.is_none() {
        // With the app owning -h, the launcher's own help is what a bare
        // `dsh -h` (no profile to hand it to) prints.
        if inner
            .iter()
            .any(|argument| matches!(argument.as_str(), "-h" | "--help"))
        {
            return Ok(Command::Help);
        }
        anyhow::bail!("--profile <name> is required");
    }
    resolve_boot(flags, inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(input: &[&str]) -> anyhow::Result<Command> {
        parse(input.iter().map(|part| (*part).to_owned()))
    }

    #[test]
    fn web_invocation_forwards_inner_arguments_verbatim() {
        let Command::Serve {
            profile,
            args: inner_args,
            overlays,
            from_default_profile,
        } = args(&[
            "web",
            "--patch",
            "one.yml",
            "--host",
            "::1",
            "--port",
            "0",
            "--patch",
            "inner.yml",
        ])
        .unwrap()
        else {
            panic!("expected web profile")
        };
        assert_eq!(profile, "web");
        assert_eq!(overlays, vec![PathBuf::from("one.yml")]);
        assert!(from_default_profile.is_none());
        assert_eq!(
            inner_args,
            ["--host", "::1", "--port", "0", "--patch", "inner.yml"]
        );
        let Command::Serve { args: inner, .. } = args(&["--profile", "web", "--help"]).unwrap()
        else {
            panic!("expected web profile")
        };
        assert_eq!(inner, ["--help"]);
    }

    #[test]
    fn invalid_invocations_do_not_produce_boot_options() {
        for input in [&["--profile"][..], &["--patch"], &["desktop"], &[]] {
            assert!(args(input).is_err(), "{input:?}");
        }
        assert!(matches!(args(&["--help"]).unwrap(), Command::Help));
        assert!(matches!(
            args(&["desktop-host"]).unwrap(),
            Command::DesktopHost {
                runtime_dir: None,
                project_dir: None
            }
        ));
        assert!(matches!(
            args(&["desktop-host", "/runtime", "/project"]).unwrap(),
            Command::DesktopHost {
                runtime_dir: Some(_),
                project_dir: Some(_)
            }
        ));
        assert!(args(&["desktop-host", "/runtime"]).is_err());
        assert!(matches!(
            args(&["mcp-server", "/a b/tasks.sock"]).unwrap(),
            Command::McpServer { socket } if socket == PathBuf::from("/a b/tasks.sock")
        ));
        assert!(args(&["mcp-server"]).is_err());
    }

    #[test]
    fn bare_token_after_a_flag_is_never_the_profile() {
        // Oracle: only argv[0] expands to `--profile <name>`; a bare token in
        // flag position starts the app's arguments, so the launch is a usage error.
        let error = args(&["--patch", "one.yml", "web"]).unwrap_err();
        assert_eq!(error.to_string(), "--profile <name> is required");
    }

    #[test]
    fn version_flag_is_launcher_owned() {
        assert!(matches!(args(&["-V"]).unwrap(), Command::Version));
        assert!(matches!(
            args(&["--profile", "web", "--version"]).unwrap(),
            Command::Version
        ));
    }

    #[test]
    fn repeated_profile_is_rejected() {
        assert_eq!(
            args(&["web", "--profile", "tui"]).unwrap_err().to_string(),
            "select a profile only once"
        );
        assert_eq!(
            args(&["--profile", "web", "--profile", "web"])
                .unwrap_err()
                .to_string(),
            "select a profile only once"
        );
    }

    #[test]
    fn help_anywhere_without_profile_prints_launcher_help() {
        assert!(matches!(args(&["-h"]).unwrap(), Command::Help));
        assert!(matches!(
            args(&["--patch", "x.yml", "--help"]).unwrap(),
            Command::Help
        ));
    }

    #[test]
    fn dump_modes_parse_and_stay_exclusive() {
        let Command::DumpConfig {
            profile,
            default_only,
            ..
        } = args(&["web", "--dump-config"]).unwrap()
        else {
            panic!("expected dump-config")
        };
        assert_eq!(profile, "web");
        assert!(!default_only);
        let Command::DumpConfig { default_only, .. } =
            args(&["web", "--dump-default-config"]).unwrap()
        else {
            panic!("expected dump-default-config")
        };
        assert!(default_only);
        assert!(args(&["web", "--dump-config", "--dump-config-schema"]).is_err());
        assert!(args(&["web", "--dump-config", "extra"]).is_err());
        assert!(args(&["web", "--dump-default-config", "--patch", "x.yml"]).is_err());
    }

    #[test]
    fn from_default_profile_is_carried() {
        let Command::Serve {
            from_default_profile,
            ..
        } = args(&["web", "--from-default-profile", "web"]).unwrap()
        else {
            panic!("expected serve")
        };
        assert_eq!(from_default_profile.as_deref(), Some("web"));
        let Command::DumpConfig {
            from_default_profile,
            ..
        } = args(&["rescue", "--dump-config", "--from-default-profile", "web"]).unwrap()
        else {
            panic!("expected dump")
        };
        assert_eq!(from_default_profile.as_deref(), Some("web"));
    }

    #[test]
    fn plugin_subcommand_matches_oracle() {
        assert!(matches!(
            args(&["plugin", "--help"]).unwrap(),
            Command::PluginHelp
        ));
        let Command::Plugin {
            profile,
            args: forwarded,
        } = args(&["plugin", "--profile", "tui", "add", "pkg"]).unwrap()
        else {
            panic!("expected plugin")
        };
        assert_eq!(profile, "tui");
        assert_eq!(forwarded, ["add", "pkg"]);
        // Missing pieces are oracle usage failures.
        assert!(args(&["plugin"]).is_err());
        assert!(args(&["plugin", "--profile", "tui"]).is_err());
        assert!(args(&["plugin", "--profile", "desktop", "add", "x"]).is_err());
        assert!(args(&["plugin", "--profile", "a", "--profile", "b", "add", "x"]).is_err());
        // Everything after the first forwarded token is verbatim, even -h.
        let Command::Plugin {
            args: forwarded, ..
        } = args(&["plugin", "--profile", "tui", "add", "--help"]).unwrap()
        else {
            panic!("expected plugin")
        };
        assert_eq!(forwarded, ["add", "--help"]);
    }
}
