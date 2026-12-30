use super::*;

/// A profile folder and an installation with the new packages.
struct Profile {
    root: tempfile::TempDir,
}

impl Profile {
    fn new(patch: &str) -> Self {
        let profile = Self {
            root: tempfile::tempdir().expect("temporary folder"),
        };
        let package = profile
            .root
            .path()
            .join("node_modules/@deepseek-ai/dsh-auxiliary-model");
        fs::create_dir_all(&package).expect("package folder");
        fs::write(package.join("package.json"), "{}").expect("package");
        fs::write(profile.path(PATCH_FILE), patch).expect("patch");
        profile
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)).ok()
    }

    async fn open(&self) -> String {
        move_old_settings(self.root.path(), self.root.path()).await;
        self.read(PATCH_FILE).expect("patch")
    }
}

const OLD: &str = r"# My settings.
- id: ui-chat
  config:
    transcriptView: verbose # keep

# Titles
- id: session-title-llm
  name: '@deepseek-ai/dsh-session-title-first-prompt-llm'
  config:
    targetWords: 7
    provider: deepseek-official # billed to the key
    model: 'deepseek-flash'
- id: timeline-experimental
  config:
    reportReasoningEffort: low # cheap
- id: translator
  config:
    provider: deepseek-account
    deepseekTimeoutMs: 90000
    deepseekMaxOutputTokens: 4096
- id: cot-translation
  config:
    # the paid one
    provider: deepseek-official
    targetLanguage: fr
- id: shell
  disabled: !!js process.platform === 'win32'
";

const NEW: &str = r"# My settings.
- id: ui-chat
  config:
    transcriptView: verbose # keep

# Titles
- id: session-title-llm
  name: '@deepseek-ai/dsh-session-title-first-prompt-llm'
  config:
    targetWords: 7
    # billed to the key
- id: timeline-experimental
  config: {}
    # cheap
- id: translator
  config:
    provider: llm
    llmTimeoutMs: 90000
    llmMaxOutputTokens: 4096
- id: cot-translation
  config:
    # the paid one
    provider: llm
    targetLanguage: fr
- id: shell
  disabled: !!js process.platform === 'win32'
- id: auxiliary-model-session-title
  config:
    model:
      provider: deepseek-official
      model: 'deepseek-flash'
- id: auxiliary-model-timeline-report
  config:
    reasoningEffort: low
- id: auxiliary-model-translation
  config:
    model:
      provider: deepseek-official
      model: deepseek-flash
    reasoningEffort: 'off'
";

#[tokio::test]
async fn old_settings_move_and_the_rest_of_the_file_stays() {
    let profile = Profile::new(OLD);
    assert_eq!(profile.open().await, NEW);
    assert_eq!(profile.read(BACKUP).as_deref(), Some(OLD));
    // A second start finds nothing to do.
    assert_eq!(profile.open().await, NEW);
    assert_eq!(profile.read(&format!("{BACKUP}-2")), None);
}

#[tokio::test]
async fn the_prefix_of_new_branches_goes_to_the_worktree_service() {
    let old = "- id: forge-panel\n  config:\n    worktreePrefix: mine/ # short\n    pollMs: 5\n";
    let profile = Profile::new(old);
    assert_eq!(
        profile.open().await,
        "- id: forge-panel\n  config:\n    # short\n    pollMs: 5\n- id: worktree\n  config:\n    namePrefix: mine/\n"
    );
    let both = format!("{old}- id: worktree\n  config:\n    namePrefix: own-\n");
    fs::write(profile.path(PATCH_FILE), &both).unwrap();
    assert!(profile.open().await.ends_with("- id: worktree\n  config:\n    namePrefix: own-\n"));
}

#[tokio::test]
async fn a_later_move_keeps_the_earlier_copy() {
    let profile = Profile::new("- id: translator\n  config:\n    provider: deepseek-official\n");
    profile.open().await;
    let again = "- id: translator\n  config:\n    provider: deepseek-account\n";
    fs::write(profile.path(PATCH_FILE), again).unwrap();
    profile.open().await;
    assert!(profile.read(BACKUP).unwrap().contains("deepseek-official"));
    assert_eq!(profile.read(&format!("{BACKUP}-2")).as_deref(), Some(again));
}

#[tokio::test]
async fn the_new_form_wins_over_the_old_key() {
    let profile = Profile::new(
        r"- id: session-title-llm
  config:
    provider: old
    model: old-model
    targetWords: 5
- id: auxiliary-model-session-title
  config:
    model: primary
- id: timeline-experimental
  config:
    reportReasoningEffort: high
    maxTasks: 5
- id: auxiliary-model-timeline-report
  config:
    reasoningEffort: low
- id: translator
  config:
    provider: deepseek-official
    llmTimeoutMs: 1000
    deepseekTimeoutMs: 2000
- id: auxiliary-model-translation
  config:
    model: { provider: mine, model: small } # my choice
",
    );
    assert_eq!(
        profile.open().await,
        r"- id: session-title-llm
  config:
    targetWords: 5
- id: auxiliary-model-session-title
  config:
    model: primary
- id: timeline-experimental
  config:
    maxTasks: 5
- id: auxiliary-model-timeline-report
  config:
    reasoningEffort: low
- id: translator
  config:
    provider: llm
    llmTimeoutMs: 1000
- id: auxiliary-model-translation
  config:
    model: { provider: mine, model: small } # my choice
"
    );
}

#[tokio::test]
async fn the_last_of_several_entries_counts_and_a_present_entry_is_filled() {
    let profile = Profile::new(
        r"- id: cot-translation
  config:
    provider: deepseek-account
- id: auxiliary-model-translation
  config:
    reasoningEffort: high
- id: cot-translation
  config:
    provider: deepseek-official
- id: auxiliary-model-translation
  disabled: false
",
    );
    assert_eq!(
        profile.open().await,
        r"- id: cot-translation
  config:
    provider: llm
- id: auxiliary-model-translation
  config:
    reasoningEffort: high
    model:
      provider: deepseek-official
      model: deepseek-flash
- id: cot-translation
  config:
    provider: llm
- id: auxiliary-model-translation
  disabled: false
"
    );
}

#[tokio::test]
async fn flow_mappings_inserted_rows_and_windows_line_breaks_are_edited_in_place() {
    let profile = Profile::new(
        "- insert:\r\n    - id: translator\r\n      name: '@deepseek-ai/dsh-experimental-translator'\r\n      config: { provider: \"deepseek-official\", deepseekTimeoutMs: 5 }\r\n- id: session-title-llm\r\n  config: { provider: p, targetWords: 5, model: !!js env.MODEL }",
    );
    assert_eq!(
        profile.open().await,
        "- insert:\r\n    - id: translator\r\n      name: '@deepseek-ai/dsh-experimental-translator'\r\n      config: { provider: llm, llmTimeoutMs: 5 }\r\n- id: session-title-llm\r\n  config: { targetWords: 5 }\r\n- id: auxiliary-model-session-title\r\n  config:\r\n    model:\r\n      provider: p\r\n      model: !!js env.MODEL\r\n- id: auxiliary-model-translation\r\n  config:\r\n    model:\r\n      provider: deepseek-official\r\n      model: deepseek-flash\r\n    reasoningEffort: 'off'\r\n",
    );
}

#[tokio::test]
async fn nothing_is_written_without_something_to_move() {
    for patch in [
        "[]\n",
        "# only a comment\n",
        "- id: translator\n  config:\n    provider: bing\n",
        "- id: translator\n  config:\n    provider: !!js env.TRANSLATOR\n",
        // Half a pair names no model.
        "- id: session-title-llm\n  config:\n    provider: alone\n",
        // Another package under a known id.
        "- id: translator\n  name: other\n  config:\n    provider: deepseek-official\n",
        "- id: translator\n  config:\n    provider: deepseek-official\n  broken: [\n",
        "[{ id: translator, config: { provider: deepseek-official } }]\n",
    ] {
        let profile = Profile::new(patch);
        assert_eq!(profile.open().await, patch);
        assert_eq!(profile.read(BACKUP), None, "{patch}");
    }
}

#[tokio::test]
async fn old_packages_leave_the_file_alone() {
    let profile = Profile::new(OLD);
    fs::remove_dir_all(profile.path("node_modules")).unwrap();
    assert_eq!(profile.open().await, OLD);
}

#[test]
fn texts_that_only_look_like_settings_stay() {
    let patch = r"- id: persona
  config:
    prompt: |
      - id: translator
        config:
          provider: deepseek-official  # not a comment
    other: 'a # b'
- id: translator
  config:
    provider: deepseek-official
";
    let after = moved(patch, false).expect("moved");
    assert!(after.starts_with(&patch[..patch.rfind("    provider").unwrap()]));
    assert!(after.contains("\n    provider: llm\n- id: auxiliary-model-translation\n"));
}
