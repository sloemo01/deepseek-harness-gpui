
fn resolve_terminal_cwd(workdir: Option<&str>, session_cwd: Option<&str>) -> Option<String> {
    match workdir.filter(|workdir| !workdir.is_empty()) {
        None => session_cwd.map(ToOwned::to_owned),
        Some(workdir) => match session_cwd.filter(|cwd| !cwd.is_empty()) {
            None => Some(normalize_segments(workdir)),
            Some(cwd) => Some(normalize_segments(&resolve_workspace_path(
                Some(cwd),
                workdir,
            ))),
        },
    }
}

struct ShellCall {
    command: String,
    description: Option<String>,
    workdir: Option<String>,
    persistent: bool,
    background: bool,
}

fn shell_call(name: &str, args: &Map<String, Value>) -> Option<ShellCall> {
    if name != "bash" && name != "pwsh" {
        return None;
    }
    let command = args.get("command")?.as_str()?;
    if command.trim().is_empty() {
        return None;
    }
    if let Some(timeout) = args.get("timeoutMs") {
        if !timeout
            .as_f64()
            .is_some_and(|value| value.is_finite() && value > 0.0)
        {
            return None;
        }
    }
    let workdir = match args.get("workdir") {
        None => None,
        Some(value) => Some(value.as_str()?.to_string()),
    };
    let background = match args.get("run_in_background") {
        None => false,
        Some(value) => value.as_bool()?,
    };
    match args.get("description") {
        None => Some(ShellCall {
            command: command.to_string(),
            description: None,
            workdir: None,
            persistent: true,
            background: false,
        }),
        Some(description) => {
            let description = description.as_str()?;
            if description.trim().is_empty() {
                return None;
            }
            Some(ShellCall {
                command: command.to_string(),
                description: Some(description.to_string()),
                workdir,
                persistent: false,
                background,
            })
        }
    }
}

struct TerminalSendCall {
    text: String,
    session_id: String,
    background: bool,
}

fn terminal_send_call(name: &str, args: &Map<String, Value>) -> Option<TerminalSendCall> {
    if name != "terminal_send" {
        return None;
    }
    let session_id = args.get("sessionId")?.as_str()?;
    let text = args.get("text")?.as_str()?;
    if session_id.is_empty() {
        return None;
    }
    if let Some(submit) = args.get("submit") {
        if !submit.is_boolean() {
            return None;
        }
    }
    let background = match args.get("run_in_background") {
        None => false,
        Some(value) => value.as_bool()?,
    };
    Some(TerminalSendCall {
        text: text.to_string(),
        session_id: session_id.to_string(),
        background,
    })
}

/// Identify a background shell launch whose result acknowledges a job.
pub fn is_background_shell_call(block: &ToolCallBlock) -> bool {
    parsed_tool_call(block)
        .and_then(|(name, args)| shell_call(&name, &args))
        .is_some_and(|call| call.background)
}

/// Identify a settled root call from the persistent Bash or PowerShell tool.
pub fn is_settled_persistent_shell_call(block: &ToolCallBlock) -> bool {
    if block.parent_call_id().is_some() || !block.is_result() {
        return false;
    }
    parsed_tool_call(block)
        .and_then(|(name, args)| shell_call(&name, &args))
        .is_some_and(|call| call.persistent)
}

/// Identify a settled foreground shell preview whose spill footer can hide the exit marker.
pub fn is_spilled_shell_call(block: &ToolCallBlock) -> bool {
    let Some(result) = block.result() else {
        return false;
    };
    let Some((name, args)) = parsed_tool_call(block) else {
        return false;
    };
    let Some(call) = shell_call(&name, &args) else {
        return false;
    };
    if call.background {
        return false;
    }
    single_result_text(result).is_some_and(has_spill_notice)
}

fn parse_exit_status(text: &str) -> (String, Option<Option<i64>>, Option<String>) {
