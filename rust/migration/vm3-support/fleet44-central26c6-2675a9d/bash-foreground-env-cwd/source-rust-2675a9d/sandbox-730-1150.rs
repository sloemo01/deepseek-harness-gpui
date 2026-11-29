# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs lines 730-1150
   730	            Self::Pwsh => "pwsh",
   731	        }
   732	    }
   733	
   734	    fn subject(self) -> &'static str {
   735	        match self {
   736	            Self::Bash => "command",
   737	            Self::Pwsh => "command",
   738	        }
   739	    }
   740	}
   741	
   742	fn shell_tool_description(kind: ShellToolKind) -> String {
   743	    let shell = match kind {
   744	        ShellToolKind::Bash => "bash",
   745	        ShellToolKind::Pwsh => "pwsh",
   746	    };
   747	    format!(
   748	        "Execute a {shell} command (`{shell} -c`) and return its stdout/stderr. Each call runs in a fresh shell; pass `workdir` instead of using `cd`. Managed `$DSH_*` variables expose current harness environment facts. Long output is truncated to its tail; the full output is saved to a file whose path is reported when available. Provide `description` before `command` in the arguments. Before any delete or move, verify that the resolved absolute target path is the intended one; never run it against a computed path you have not checked. An unset variable expands to an empty string, so guard variables in such paths with `${{VAR:?}}`. Commands may run under a file sandbox; a blocked file operation is reported as `[sandbox: file access denied under <mode> mode]`, a policy denial: do not retry another way."
   749	    )
   750	}
   751	
   752	fn shell_parameters(kind: ShellToolKind) -> Map<String, Value> {
   753	    let command_name = kind.tool_name();
   754	    json!({
   755	        "type": "object",
   756	        "additionalProperties": false,
   757	        "required": ["description", "command"],
   758	        "properties": {
   759	            "description": {
   760	                "type": "string",
   761	                "description": "Clear, concise description of what this command does in active voice, 5-10 words (shown in the UI). Examples: \"ls\" → \"List files in current directory\"; \"git status\" → \"Show working tree status\"; \"npm install\" → \"Install package dependencies\"."
   762	            },
   763	            "command": {
   764	                "type": "string",
   765	                "description": format!("The {command_name} command to execute.")
   766	            },
   767	            "timeoutMs": {
   768	                "type": "number",
   769	                "description": "Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry."
   770	            },
   771	            "workdir": {
   772	                "type": "string",
   773	                "description": "Working directory for this command. Defaults to the session workspace; a relative path is resolved against it."
   774	            },
   775	            "run_in_background": {
   776	                "type": "boolean",
   777	                "description": "Run this command as a background job and return immediately. Use the job tools to read output, wait, or kill it."
   778	            },
   779	            "sandbox_permissions": {
   780	                "type": "string",
   781	                "enum": ["workspace-write", "danger-full-access"],
   782	                "description": dsh_sandbox_sandbox::units::u110b::sandbox_permissions_description(kind.subject())
   783	            },
   784	            "justification": {
   785	                "type": "string",
   786	                "description": "Required with sandbox_permissions: one sentence for the user explaining why this exact command needs the wider access. Use the language of the user’s current request."
   787	            }
   788	        }
   789	    })
   790	    .as_object()
   791	    .expect("shell parameters object")
   792	    .clone()
   793	}
   794	
   795	fn stream_schema() -> Value {
   796	    json!({
   797	        "type": "object",
   798	        "additionalProperties": false,
   799	        "required": ["text", "truncated"],
   800	        "properties": {
   801	            "text": { "type": "string" },
   802	            "truncated": { "type": "boolean" },
   803	            "spillPath": { "type": "string" }
   804	        }
   805	    })
   806	}
   807	
   808	fn shell_output_schema() -> Value {
   809	    let foreground = json!({
   810	        "type": "object",
   811	        "additionalProperties": false,
   812	        "required": ["kind", "cwd", "exitCode", "signal", "timedOut", "aborted", "timeoutMs", "stdout", "stderr"],
   813	        "properties": {
   814	            "kind": { "type": "string", "const": "foreground" },
   815	            "cwd": { "type": "string" },
   816	            "exitCode": { "oneOf": [{ "type": "number" }, { "type": "null" }] },
   817	            "signal": { "oneOf": [{ "type": "string" }, { "type": "null" }] },
   818	            "timedOut": { "type": "boolean" },
   819	            "aborted": { "type": "boolean" },
   820	            "stopped": { "type": "string" },
   821	            "timeoutMs": { "type": "number" },
   822	            "stdout": stream_schema(),
   823	            "stderr": stream_schema(),
   824	            "sandbox": {
   825	                "type": "object",
   826	                "additionalProperties": false,
   827	                "required": ["mode", "denied"],
   828	                "properties": {
   829	                    "mode": { "type": "string" },
   830	                    "denied": { "type": "boolean" },
   831	                    "enforcement": { "type": "string" },
   832	                    "runnerFailed": { "type": "boolean" }
   833	                }
   834	            }
   835	        }
   836	    });
   837	    json!({
   838	        "oneOf": [
   839	            foreground,
   840	            {
   841	                "type": "object",
   842	                "additionalProperties": false,
   843	                "required": ["kind", "jobId", "cwd"],
   844	                "properties": {
   845	                    "kind": { "type": "string", "const": "background" },
   846	                    "jobId": { "type": "string" },
   847	                    "cwd": { "type": "string" }
   848	                }
   849	            },
   850	            {
   851	                "type": "object",
   852	                "additionalProperties": false,
   853	                "required": ["kind", "cwd", "jobId", "timeoutMs", "output"],
   854	                "properties": {
   855	                    "kind": { "type": "string", "const": "promoted" },
   856	                    "cwd": { "type": "string" },
   857	                    "jobId": { "type": "string" },
   858	                    "timeoutMs": { "type": "number" },
   859	                    "output": { "type": "string" }
   860	                }
   861	            }
   862	        ]
   863	    })
   864	}
   865	
   866	fn schema_violation_error(schema: &Value, args: &Value) -> Result<(), HarnessError> {
   867	    let violations = validate_json_schema_value(schema, args, "");
   868	    if violations.is_empty() {
   869	        Ok(())
   870	    } else {
   871	        Err(tool_args_error(&violations))
   872	    }
   873	}
   874	
   875	fn shell_arg_error(message: impl Into<String>) -> HarnessError {
   876	    tool_args_error(&[message.into()])
   877	}
   878	
   879	fn signal_name(signal: i32) -> String {
   880	    match signal {
   881	        1 => "SIGHUP".into(),
   882	        2 => "SIGINT".into(),
   883	        3 => "SIGQUIT".into(),
   884	        6 => "SIGABRT".into(),
   885	        9 => "SIGKILL".into(),
   886	        13 => "SIGPIPE".into(),
   887	        15 => "SIGTERM".into(),
   888	        other => other.to_string(),
   889	    }
   890	}
   891	
   892	#[derive(Debug)]
   893	struct NormalizedShellResult {
   894	    cwd: PathBuf,
   895	    exit_code: Option<i32>,
   896	    signal: Option<String>,
   897	    timed_out: bool,
   898	    aborted: bool,
   899	    timeout_ms: u64,
   900	    stdout_text: String,
   901	    stdout_truncated: bool,
   902	    stdout_spill: Option<PathBuf>,
   903	    stderr_text: String,
   904	    stderr_truncated: bool,
   905	    stderr_spill: Option<PathBuf>,
   906	    sandbox_mode: Option<SandboxMode>,
   907	    sandbox_denied: bool,
   908	    sandbox_enforcement: Option<dsh_sandbox_sandbox::units::u110b::Enforcement>,
   909	    sandbox_runner_failed: bool,
   910	}
   911	
   912	impl NormalizedShellResult {
   913	    fn from_bash(cwd: PathBuf, result: BashRunResult) -> Self {
   914	        Self {
   915	            cwd,
   916	            exit_code: result.exit_code,
   917	            signal: result.signal.map(signal_name),
   918	            timed_out: result.timed_out,
   919	            aborted: result.aborted,
   920	            timeout_ms: u64::try_from(result.timeout_ms()).unwrap_or(u64::MAX),
   921	            stdout_text: result.stdout.text,
   922	            stdout_truncated: result.stdout.truncated,
   923	            stdout_spill: None,
   924	            stderr_text: result.stderr.text,
   925	            stderr_truncated: result.stderr.truncated,
   926	            stderr_spill: None,
   927	            sandbox_mode: result.sandbox.as_ref().map(|sandbox| sandbox.mode),
   928	            sandbox_denied: result
   929	                .sandbox
   930	                .as_ref()
   931	                .is_some_and(|sandbox| sandbox.denied),
   932	            sandbox_enforcement: result
   933	                .sandbox
   934	                .as_ref()
   935	                .and_then(|sandbox| sandbox.enforcement),
   936	            sandbox_runner_failed: result
   937	                .sandbox
   938	                .as_ref()
   939	                .is_some_and(|sandbox| sandbox.runner_failed),
   940	        }
   941	    }
   942	
   943	    fn from_pwsh(
   944	        cwd: PathBuf,
   945	        result: dsh_shell_pwsh_sandbox::units::u109b::ShellRunResult,
   946	    ) -> Self {
   947	        Self {
   948	            cwd,
   949	            exit_code: result.exit_code,
   950	            signal: result.signal.map(signal_name),
   951	            timed_out: result.timed_out,
   952	            aborted: result.aborted,
   953	            timeout_ms: result.timeout_ms,
   954	            stdout_text: result.stdout.text,
   955	            stdout_truncated: result.stdout.truncated,
   956	            stdout_spill: result.stdout.spill_path,
   957	            stderr_text: result.stderr.text,
   958	            stderr_truncated: result.stderr.truncated,
   959	            stderr_spill: result.stderr.spill_path,
   960	            sandbox_mode: result.sandbox.as_ref().map(|sandbox| sandbox.mode),
   961	            sandbox_denied: result
   962	                .sandbox
   963	                .as_ref()
   964	                .is_some_and(|sandbox| sandbox.denied),
   965	            sandbox_enforcement: result
   966	                .sandbox
   967	                .as_ref()
   968	                .and_then(|sandbox| sandbox.enforcement),
   969	            sandbox_runner_failed: result
   970	                .sandbox
   971	                .as_ref()
   972	                .is_some_and(|sandbox| sandbox.runner_failed),
   973	        }
   974	    }
   975	
   976	    fn stream(text: &str, truncated: bool, spill: Option<&PathBuf>) -> Value {
   977	        let mut stream = json!({ "text": text, "truncated": truncated });
   978	        if truncated {
   979	            stream["spillPath"] = spill
   980	                .map(|path| json!(path.to_string_lossy()))
   981	                .unwrap_or(Value::Null);
   982	            if stream["spillPath"].is_null() {
   983	                stream
   984	                    .as_object_mut()
   985	                    .expect("stream object")
   986	                    .remove("spillPath");
   987	            }
   988	        } else if let Some(path) = spill {
   989	            stream["spillPath"] = json!(path.to_string_lossy());
   990	        }
   991	        stream
   992	    }
   993	
   994	    fn to_value(&self) -> Value {
   995	        let mut value = json!({
   996	            "kind": "foreground",
   997	            "cwd": self.cwd.to_string_lossy(),
   998	            "exitCode": self.exit_code,
   999	            "signal": self.signal,
  1000	            "timedOut": self.timed_out,
  1001	            "aborted": self.aborted,
  1002	            "timeoutMs": self.timeout_ms,
  1003	            "stdout": Self::stream(&self.stdout_text, self.stdout_truncated, self.stdout_spill.as_ref()),
  1004	            "stderr": Self::stream(&self.stderr_text, self.stderr_truncated, self.stderr_spill.as_ref()),
  1005	        });
  1006	        if let Some(mode) = self.sandbox_mode {
  1007	            let mut sandbox = json!({ "mode": mode.as_str(), "denied": self.sandbox_denied });
  1008	            if let Some(enforcement) = self.sandbox_enforcement {
  1009	                sandbox["enforcement"] = json!(match enforcement {
  1010	                    dsh_sandbox_sandbox::units::u110b::Enforcement::Full => "full",
  1011	                    dsh_sandbox_sandbox::units::u110b::Enforcement::Partial => "partial",
  1012	                });
  1013	            }
  1014	            if self.sandbox_runner_failed {
  1015	                sandbox["runnerFailed"] = json!(true);
  1016	            }
  1017	            value["sandbox"] = sandbox;
  1018	        }
  1019	        value
  1020	    }
  1021	}
  1022	
  1023	fn rendered_stream(stream: Option<&Value>) -> String {
  1024	    let Some(stream) = stream else {
  1025	        return String::new();
  1026	    };
  1027	    let text = stream
  1028	        .get("text")
  1029	        .and_then(Value::as_str)
  1030	        .unwrap_or_default();
  1031	    if stream.get("truncated").and_then(Value::as_bool) != Some(true) {
  1032	        return text.to_owned();
  1033	    }
  1034	    let spill = stream
  1035	        .get("spillPath")
  1036	        .and_then(Value::as_str)
  1037	        .unwrap_or("(unavailable)");
  1038	    format!("{text}\n[output truncated; full output: {spill}]")
  1039	}
  1040	
  1041	fn render_shell_result(value: &Value) -> String {
  1042	    match value.get("kind").and_then(Value::as_str) {
  1043	        Some("background") => {
  1044	            return format!(
  1045	                "[running in background job {}]",
  1046	                value
  1047	                    .get("jobId")
  1048	                    .and_then(Value::as_str)
  1049	                    .unwrap_or_default()
  1050	            );
  1051	        }
  1052	        Some("promoted") => {
  1053	            let output = value
  1054	                .get("output")
  1055	                .and_then(Value::as_str)
  1056	                .unwrap_or_default();
  1057	            let body = if output.is_empty() {
  1058	                String::new()
  1059	            } else if output.ends_with('\n') {
  1060	                output.to_owned()
  1061	            } else {
  1062	                format!("{output}\n")
  1063	            };
  1064	            return format!(
  1065	                "{}[still running after {}ms; moved to background job {}]",
  1066	                body,
  1067	                value
  1068	                    .get("timeoutMs")
  1069	                    .and_then(Value::as_f64)
  1070	                    .unwrap_or_default(),
  1071	                value
  1072	                    .get("jobId")
  1073	                    .and_then(Value::as_str)
  1074	                    .unwrap_or_default()
  1075	            );
  1076	        }
  1077	        _ => {}
  1078	    }
  1079	    let stdout = rendered_stream(value.get("stdout"));
  1080	    let stderr = rendered_stream(value.get("stderr"));
  1081	    let mut body = stdout;
  1082	    if !stderr.is_empty() {
  1083	        if !body.is_empty() && !body.ends_with('\n') {
  1084	            body.push('\n');
  1085	        }
  1086	        body.push_str("[stderr]\n");
  1087	        body.push_str(&stderr);
  1088	    }
  1089	    if body.is_empty() {
  1090	        body.push_str("(no output)");
  1091	    }
  1092	    let mut markers = Vec::new();
  1093	    let sandbox = value.get("sandbox");
  1094	    let runner_failed = sandbox
  1095	        .and_then(|sandbox| sandbox.get("runnerFailed"))
  1096	        .and_then(Value::as_bool)
  1097	        == Some(true);
  1098	    if runner_failed {
  1099	        let mode = sandbox
  1100	            .and_then(|sandbox| sandbox.get("mode"))
  1101	            .and_then(Value::as_str)
  1102	            .unwrap_or("unknown");
  1103	        markers.push(format!(
  1104	            "[sandbox: the sandbox runner itself failed under {mode} mode — the command did not run; this is a sandbox problem, not a command failure]"
  1105	        ));
  1106	    } else if sandbox
  1107	        .and_then(|sandbox| sandbox.get("denied"))
  1108	        .and_then(Value::as_bool)
  1109	        == Some(true)
  1110	    {
  1111	        let mode = sandbox
  1112	            .and_then(|sandbox| sandbox.get("mode"))
  1113	            .and_then(Value::as_str)
  1114	            .and_then(|mode| SandboxMode::from_str(mode).ok())
  1115	            .unwrap_or(SandboxMode::ReadOnly);
  1116	        markers.push(sandbox_denial_marker(mode));
  1117	        markers.push(dsh_sandbox_sandbox::units::u110b::escalation_hint_marker(
  1118	            "command",
  1119	        ));
  1120	    }
  1121	    if value.get("timedOut").and_then(Value::as_bool) == Some(true) {
  1122	        markers.push(format!(
  1123	            "[timed out after {}ms]",
  1124	            value
  1125	                .get("timeoutMs")
  1126	                .and_then(Value::as_f64)
  1127	                .unwrap_or_default()
  1128	        ));
  1129	    }
  1130	    if let Some(stopped) = value.get("stopped").and_then(Value::as_str) {
  1131	        markers.push(format!("[stopped: {stopped}]"));
  1132	    }
  1133	    if let Some(signal) = value.get("signal").and_then(Value::as_str) {
  1134	        markers.push(format!("[killed by signal: {signal}]"));
  1135	    } else if value.get("exitCode").and_then(Value::as_i64) != Some(0) {
  1136	        markers.push(format!(
  1137	            "[exit code: {}]",
  1138	            value
  1139	                .get("exitCode")
  1140	                .and_then(Value::as_i64)
  1141	                .unwrap_or_default()
  1142	        ));
  1143	    }
  1144	    if markers.is_empty() {
  1145	        return body;
  1146	    }
  1147	    if !body.ends_with('\n') {
  1148	        body.push('\n');
  1149	    }
  1150	    body + &markers.join("\n")
