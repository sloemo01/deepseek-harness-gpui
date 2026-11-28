# Focused evidence log

## Oracle retry behavior

`/Users/devin/repos/deepseek-harness/packages/client/ui-shortcuts/src/client/Editor.tsx`:

```text
37:  const [retry, setRetry] = useState<ShortcutBinding | null>(null)
56:    if (result.status === 'saved') onSaved()
57:    else { setRetry(operation.type === 'set' ? operation.binding : null); report(shortcutFailure(result, [...catalog, ...fixed], t, runtime)) }
60:    setCandidate(binding); setCaptured(true); setRetry(null)
69:    if (stale) { setRetry(binding); report(t('stale')); return }
120:        setCandidate(pending); setCaptured(desktopChords); setMessage(''); setRetry(null)
171:        onClick={() => { if (!writing.current) { restart.current(); setCaptured(false); setMessage(''); setRetry(null) } }}>
178:    {retry !== null && !stale && <button type="button" className={css.inlineAction} disabled={readonly}
179:      onClick={() => { capture(retry, target.id) }}>{t('retry-save')}</button>}
```

## Rust implementation after fix

`/Users/devin/dsh2-lane-shortcuts-editor-parity/rust/crates/client/ui-shortcuts/src/units/u142c/view.rs`:

```text
66:    retry: Option<Chord>,
339:            editor.retry = match write {
489:            editor.retry = None;
515:            super::Review::Stale => {
517:                    editor.retry = Some(binding.clone());
672:                    editor.retry = None;
819:                            editor.retry = None;
896:                "shortcut-retry-save",
```

## Validation transcript extracts

```text
$ CARGO_TARGET_DIR=/tmp/dsh2-shortcuts-editor-parity-target cargo check -p dsh-client-ui-shortcuts
...
Checking dsh-client-ui-shortcuts v0.0.0 (/Users/devin/dsh2-lane-shortcuts-editor-parity/rust/crates/client/ui-shortcuts)
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 50s
warning: the following packages contain code that will be rejected by a future version of Rust: block v0.1.6, proc-macro-error2 v2.0.1
```

`cargo test -p dsh-client-ui-shortcuts --lib` was attempted twice. Both runs stopped during dependency compilation/linking due shared VM disk exhaustion before crate tests executed. Representative errors:

```text
error: failed to build archive ... libtokio-....rlib: No space left on device (os error 28)
error: linking with `cc` failed ... ld: write() failed, errno=28 (No space left on device)
error: couldn't create a temp dir: No space left on device (os error 28)
rustc-LLVM ERROR: IO failure on output stream: No space left on device
```

After validation the required target directory was removed:

```text
rm -rf /tmp/dsh2-shortcuts-editor-parity-target
test ! -e /tmp/dsh2-shortcuts-editor-parity-target && echo removed
removed
```

## Static integration-gap evidence

`/Users/devin/dsh-main-7e08/rust/apps/dsh-gpui/src/shortcuts.rs` exists and defines `ShortcutSystem`, `create_registry`, `create_persistence`, `validate_chord`, `snapshot`, `edit_for_write`, `save_result`, and `ui_platform`.

`/Users/devin/dsh-main-7e08/rust/apps/dsh-gpui/src/main.rs` contains no `mod shortcuts;`, no `ShortcutSystem` fields/references, no Keyboard shortcuts settings row, and still directly registers keybindings near lines 6020-6029:

```text
KeyBinding::new("secondary-b", ToggleSidebar, None)
KeyBinding::new("secondary-n", NewSession, None)
KeyBinding::new("tab", FocusNext, None)
KeyBinding::new("shift-tab", FocusPrevious, None)
KeyBinding::new("escape", CloseDrawer, None)
KeyBinding::new("secondary-j", ToggleTerminal, None)
KeyBinding::new("secondary-t", NewTerminal, None)
KeyBinding::new("secondary-shift-f", ToggleFiles, None)
KeyBinding::new("secondary-comma", OpenSettings, None)
KeyBinding::new("cmd-q", Quit, None)
```
