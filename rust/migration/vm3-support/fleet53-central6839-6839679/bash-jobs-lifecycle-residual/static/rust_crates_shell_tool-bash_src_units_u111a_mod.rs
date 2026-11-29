     1	use async_trait::async_trait;
     2	use dsh_fs_fs::units::u113a::tool_facade::{
     3	    Tool, ToolContext, ToolError, ToolSchema, canonical_tool_schema,
     4	};
     5	use dsh_shell_shell::{ShellExecutor, ShellRequest};
     6	use dsh_subprocess_subprocess::{CancellationToken, OutputRead, StopReason};
     7	use serde::{Deserialize, Serialize};
     8	use serde_json::{Value, json};
     9	use std::ffi::OsString;
    10	use std::io;
    11	use std::path::PathBuf;
    12	use std::time::Duration;
    13	
    14	const DESCRIPTION: &str = concat!(
    15	    "Execute a bash command (`bash -c`) and return its stdout/stderr. ",
    16	    "Each call runs in a fresh shell; pass `workdir` instead of using `cd`. ",
    17	    "Managed `$DSH_*` variables expose current harness environment facts. ",
    18	    "Long output is truncated to its tail; the full output is saved to a file whose path is reported when available. ",
    19	    "Provide `description` before `command` in the arguments. ",
    20	    "Before any delete or move, verify that the resolved absolute target path is the intended one; never run it against a computed path you have not checked. ",
    21	    "An unset variable expands to an empty string, so guard variables in such paths with `${VAR:?}`. ",
    22	    "Commands may run under a file sandbox; a blocked file operation is reported as `[sandbox: file access denied under <mode> mode]`, a policy denial: do not retry another way.",
    23	);
    24	
    25	#[derive(Deserialize)]
    26	#[serde(rename_all = "camelCase", deny_unknown_fields)]
    27	struct Args {
    28	    #[serde(rename = "description")]
    29	    _description: String,
    30	    command: String,
    31	    timeout_ms: Option<f64>,
    32	    workdir: Option<PathBuf>,
    33	}
    34	
    35	#[derive(Debug, Serialize)]
    36	pub struct Stream {
    37	    pub text: String,
    38	    pub truncated: bool,
    39	}
    40	
    41	impl From<OutputRead> for Stream {
    42	    fn from(read: OutputRead) -> Self {
    43	        Self {
    44	            text: read.text().into_owned(),
    45	            truncated: read.lossy,
    46	        }
    47	    }
    48	}
    49	
    50	#[derive(Debug, Serialize)]
    51	#[serde(rename_all = "camelCase")]
    52	pub struct Foreground {
    53	    kind: &'static str,
    54	    pub cwd: PathBuf,
    55	    pub exit_code: Option<i32>,
    56	    pub signal: Option<String>,
    57	    pub timed_out: bool,
    58	    pub aborted: bool,
    59	    pub timeout_ms: u64,
    60	    pub stdout: Stream,
    61	    pub stderr: Stream,
    62	}
    63	
    64	impl Foreground {
    65	    pub fn render(&self) -> String {
    66	        fn stream_text(stream: &Stream) -> String {
    67	            if stream.truncated {
    68	                format!(
    69	                    "{}\n[output truncated; full output: (unavailable)]",
    70	                    stream.text
    71	                )
    72	            } else {
    73	                stream.text.clone()
    74	            }
    75	        }
    76	
    77	        let mut body = stream_text(&self.stdout);
    78	        let stderr = stream_text(&self.stderr);
    79	        if !stderr.is_empty() {
    80	            if !body.is_empty() && !body.ends_with('\n') {
    81	                body.push('\n');
    82	            }
    83	            body.push_str("[stderr]\n");
    84	            body.push_str(&stderr);
    85	        }
    86	        if body.is_empty() {
    87	            body.push_str("(no output)");
    88	        }
    89	        let mut append_marker = |text: String| {
    90	            if !body.ends_with('\n') {
    91	                body.push('\n');
    92	            }
    93	            body.push_str(&text);
    94	        };
    95	        if self.timed_out {
    96	            append_marker(format!("[timed out after {}ms]", self.timeout_ms));
    97	        }
    98	        if let Some(signal) = &self.signal {
    99	            append_marker(format!("[killed by signal: {signal}]"));
   100	        } else if let Some(code) = self.exit_code.filter(|&code| code != 0) {
   101	            append_marker(format!("[exit code: {code}]"));
   102	        }
   103	        body
   104	    }
   105	}
   106	
   107	pub struct BashTool {
   108	    shell: ShellExecutor,
   109	    environment: Vec<(OsString, OsString)>,
   110	}
   111	
   112	impl BashTool {
   113	    pub fn new(shell: ShellExecutor, environment: Vec<(OsString, OsString)>) -> Self {
   114	        Self { shell, environment }
   115	    }
   116	
   117	    pub async fn run(&self, input: Value, context: &ToolContext) -> Result<Foreground, ToolError> {
   118	        let args: Args = serde_json::from_value(input)
   119	            .map_err(|error| ToolError::invalid_args(error.to_string()))?;
   120	        let timeout = args
   121	            .timeout_ms
   122	            .map(|milliseconds| {
   123	                Duration::try_from_secs_f64(milliseconds / 1000.0)
   124	                    .ok()
   125	                    .filter(|timeout| !timeout.is_zero())
   126	                    .ok_or_else(|| {
   127	                        ToolError::invalid_args("timeoutMs must be a positive finite number")
   128	                    })
   129	            })
   130	            .transpose()?;
   131	        context.check_cancelled()?;
   132	        let cwd = args
   133	            .workdir
   134	            .as_ref()
   135	            .map_or_else(|| context.cwd.clone(), |path| context.cwd.join(path));
   136	        let cancellation = CancellationToken::default();
   137	        let spec = self
   138	            .shell
   139	            .resolve(ShellRequest {
   140	                command: args.command,
   141	                cwd: Some(cwd.clone()),
   142	                timeout,
   143	                cancellation: cancellation.clone(),
   144	                env: self
   145	                    .environment
   146	                    .iter()
   147	                    .map(|(key, value)| (key.clone(), Some(value.clone())))
   148	                    .collect(),
   149	                ..Default::default()
   150	            })
   151	            .map_err(|error| ToolError::invalid_args(error.to_string()))?;
   152	        let timeout_ms = u64::try_from(spec.timeout().as_millis()).unwrap_or(u64::MAX);
   153	        let process = self.shell.execute(spec).map_err(spawn_failure)?;
   154	        let mut wait = process.wait();
   155	        let outcome = tokio::select! {
   156	            biased;
   157	            outcome = &mut wait => outcome,
   158	            () = context.cancelled() => { cancellation.cancel(); wait.await }
   159	        }
   160	        .map_err(spawn_failure)?;
   161	        if outcome.stopped == Some(StopReason::Cancelled) {
   162	            context.check_cancelled()?;
   163	        }
   164	        Ok(Foreground {
   165	            kind: "foreground",
   166	            cwd,
   167	            exit_code: outcome.exit_code,
   168	            signal: outcome.signal.map(signal_name),
   169	            timed_out: outcome.stopped == Some(StopReason::TimedOut),
   170	            aborted: false,
   171	            timeout_ms,
   172	            stdout: outcome.stdout.into(),
   173	            stderr: outcome.stderr.into(),
   174	        })
   175	    }
   176	}
   177	
   178	fn spawn_failure(error: io::Error) -> ToolError {
   179	    let (code, detail) = if error.kind() == io::ErrorKind::NotFound {
   180	        (
   181	            "SUBPROCESS_SPAWN_NOT_FOUND",
   182	            format!("the program or the working directory does not exist ({error})"),
   183	        )
   184	    } else {
   185	        ("SUBPROCESS_SPAWN_FAILED", error.to_string())
   186	    };
   187	    ToolError::new(
   188	        "SubprocessError",
   189	        code,
   190	        format!("cannot start \"bash\": {detail}"),
   191	    )
   192	}
   193	
   194	fn signal_name(signal: i32) -> String {
   195	    #[cfg(unix)]
   196	    {
   197	        let name = match signal {
   198	            libc::SIGHUP => "SIGHUP",
   199	            libc::SIGINT => "SIGINT",
   200	            libc::SIGQUIT => "SIGQUIT",
   201	            libc::SIGABRT => "SIGABRT",
   202	            libc::SIGKILL => "SIGKILL",
   203	            libc::SIGTERM => "SIGTERM",
   204	            libc::SIGPIPE => "SIGPIPE",
   205	            libc::SIGSEGV => "SIGSEGV",
   206	            libc::SIGBUS => "SIGBUS",
   207	            libc::SIGILL => "SIGILL",
   208	            libc::SIGFPE => "SIGFPE",
   209	            libc::SIGALRM => "SIGALRM",
   210	            libc::SIGUSR1 => "SIGUSR1",
   211	            libc::SIGUSR2 => "SIGUSR2",
   212	            libc::SIGTRAP => "SIGTRAP",
   213	            _ => return format!("SIG{signal}"),
   214	        };
   215	        return String::from(name);
   216	    }
   217	    #[cfg(not(unix))]
   218	    format!("SIG{signal}")
   219	}
   220	
   221	#[async_trait]
   222	impl Tool for BashTool {
   223	    fn schema(&self) -> ToolSchema {
   224	        canonical_tool_schema(
   225	            "bash",
   226	            DESCRIPTION,
   227	            json!({
   228	                "type":"object", "required":["description","command"], "properties": {
   229	                    "description": {"type":"string", "description": "Clear, concise description of what this command does in active voice, 5-10 words (shown in the UI). Examples: \"ls\" → \"List files in current directory\"; \"git status\" → \"Show working tree status\"; \"npm install\" → \"Install package dependencies\"."},
   230	                    "command": {"type":"string", "description":"The bash command to execute."},
   231	                    "timeoutMs": {"type":"number", "description":"Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry."},
   232	                    "workdir": {"type":"string", "description":"Working directory for this command. Defaults to the session workspace; a relative path is resolved against it."}
   233	                }
   234	            }),
   235	        )
   236	    }
   237	
   238	    fn output_schema(&self) -> Value {
   239	        let stream = json!({"type":"object", "additionalProperties":false, "required":["text","truncated"],
   240	            "properties":{"text":{"type":"string"},"truncated":{"type":"boolean"}}});
   241	        json!({"type":"object", "additionalProperties":false,
   242	            "required":["kind","cwd","exitCode","signal","timedOut","aborted","timeoutMs","stdout","stderr"],
   243	            "properties":{"kind":{"const":"foreground"},"cwd":{"type":"string"},
   244	                "exitCode":{"oneOf":[{"type":"integer"},{"type":"null"}]},
   245	                "signal":{"oneOf":[{"type":"string"},{"type":"null"}]},
   246	                "timedOut":{"type":"boolean"},"aborted":{"type":"boolean"},"timeoutMs":{"type":"number"},
   247	                "stdout":stream, "stderr":stream}})
   248	    }
   249	
   250	    async fn execute(&self, input: Value, context: &ToolContext) -> Result<Value, ToolError> {
   251	        serde_json::to_value(self.run(input, context).await?)
   252	            .map_err(|error| ToolError::new("ToolError", "TOOL_RESULT_INVALID", error.to_string()))
   253	    }
   254	}
   255	
   256	#[cfg(all(test, unix))]
   257	mod tests {
   258	    use super::*;
   259	    use dsh_shell_bash_local::units::u110b::{default_config, local_bash};
   260	
   261	    #[tokio::test]
   262	    async fn renders_nonzero_and_empty_results_and_refuses_pre_cancelled_calls() {
   263	        let cwd = std::env::current_dir().unwrap();
   264	        let mut config = default_config(cwd.clone());
   265	        config.program = "/bin/bash".into();
   266	        let tool = BashTool::new(local_bash(config), Vec::new());
   267	        let context = ToolContext {
   268	            cwd,
   269	            cancellation: Default::default(),
   270	        };
   271	        let run = |command: &str| {
   272	            tool.run(
   273	                json!({"description":"Run command","command":command}),
   274	                &context,
   275	            )
   276	        };
   277	        let result = run("printf 'out'; printf 'err' >&2; exit 7").await.unwrap();
   278	        assert_eq!(result.render(), "out\n[stderr]\nerr\n[exit code: 7]");
   279	        assert_eq!(run(":").await.unwrap().render(), "(no output)");
   280	        let error = tool.execute(json!({}), &context).await.unwrap_err();
   281	        assert_eq!(error.code, "INVALID_ARGS");
   282	        context.cancellation.cancel();
   283	        assert_eq!(run(":").await.unwrap_err().code, "ABORTED");
   284	    }
   285	}
   286	
   287	pub mod background;
   288	
   289	pub mod native {
   290	    //! Migration unit `u111a`: native bash shell tool behavior.
   291	    //!
   292	    //! This module owns argument validation, foreground process execution, output
   293	    //! retention, model-facing rendering, and the pure presentation parsing rules.
   294	    //! Commands are argv-launched (`%SHELL%` plus fixed wrapper arguments), never
   295	    //! concatenated into another shell string by Rust.
   296	
   297	    use std::io::Read;
   298	    use std::path::{Path, PathBuf};
   299	    use std::process::{Command, ExitStatus, Stdio};
   300	    use std::thread;
   301	    use std::time::{Duration, Instant};
   302	
   303	    pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;
   304	    pub const MAX_TIMEOUT_MS: u64 = 600_000;
   305	    pub const OUTPUT_TAIL_BYTES: usize = 32 * 1024;
   306	    pub const SHELL_PROGRAM: &str = "bash";
   307	    pub const DSH_ENV_PREFIX: &str = "DSH_";
   308	
   309	    #[derive(Debug, Clone, PartialEq, Eq)]
   310	    pub struct ToolArgsError(pub Vec<String>);
   311	    impl std::fmt::Display for ToolArgsError {
   312	        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
   313	            f.write_str(&self.0.join("\n"))
   314	        }
   315	    }
   316	    impl std::error::Error for ToolArgsError {}
   317	    fn invalid(message: impl Into<String>) -> ToolArgsError {
   318	        ToolArgsError(vec![message.into()])
   319	    }
   320	
   321	    #[derive(Debug, Clone, PartialEq, Eq)]
   322	    pub struct ShellToolArgs {
   323	        pub command: String,
   324	        pub description: String,
   325	        pub timeout_ms: Option<u64>,
   326	        pub workdir: Option<PathBuf>,
   327	        pub run_in_background: bool,
   328	        pub sandbox_permissions: Option<String>,
   329	        pub justification: Option<String>,
   330	    }
   331	
   332	    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   333	    pub struct AdvertisedArgs {
   334	        pub escalation: bool,
   335	        pub background: bool,
   336	    }
   337	
   338	    /// JavaScript `trim` whitespace: the exact Unicode set `String.prototype.trim`
   339	    /// strips, which excludes characters Rust's `char::is_whitespace` treats as
   340	    /// whitespace (such as NEL U+0085).
   341	    fn is_javascript_trim_whitespace(c: char) -> bool {
   342	        matches!(
   343	            c,
   344	            '\t' | '\n' | '\u{000b}'
   345	                | '\u{000c}'
   346	                | '\r'
   347	                | '\u{0020}'
   348	                | '\u{00a0}'
   349	                | '\u{1680}'
   350	                | '\u{2000}'..='\u{200a}'
   351	                | '\u{2028}'
   352	                | '\u{2029}'
   353	                | '\u{202f}'
   354	                | '\u{205f}'
   355	                | '\u{3000}'
   356	                | '\u{feff}'
   357	        )
   358	    }
   359	
   360	    fn javascript_trim(value: &str) -> &str {
   361	        value.trim_matches(is_javascript_trim_whitespace)
   362	    }
   363	
   364	    /// Oracle `validateEscalationArgs` from `@deepseek-ai/dsh-sandbox`: pairing
   365	    /// checks a tool schema cannot express. Fails fast on the first violation
   366	    /// with the oracle's exact message; the mode VALUE is never validated here —
   367	    /// an unsupported or not-wider target is the execution-time strict-widening
   368	    /// failure (`SANDBOX_ESCALATION_INVALID_ARGUMENT`) inside `approveEscalation`.
   369	    pub fn validate_escalation_args(
   370	        permissions: Option<&str>,
   371	        justification: Option<&str>,
   372	    ) -> Result<(), ToolArgsError> {
   373	        if permissions.is_some() && justification.is_none() {
   374	            return Err(invalid(
   375	                "invalid escalation: sandbox_permissions requires a justification",
   376	            ));
   377	        }
   378	        if justification.is_some() && permissions.is_none() {
   379	            return Err(invalid(
   380	                "invalid escalation: justification is only valid together with sandbox_permissions",
   381	            ));
   382	        }
   383	        if justification.is_some_and(|text| javascript_trim(text).is_empty()) {
   384	            return Err(invalid(
   385	                "invalid justification: expected a non-empty sentence",
   386	            ));
   387	        }
   388	        Ok(())
   389	    }
   390	
   391	    pub fn validate_args(
   392	        args: &ShellToolArgs,
   393	        effective_mode: Option<&str>,
   394	        advertised: AdvertisedArgs,
   395	    ) -> Result<(), ToolArgsError> {
   396	        if args.command.trim().is_empty() {
   397	            return Err(invalid("invalid command: expected a non-empty string"));
   398	        }
   399	        if args.description.trim().is_empty() {
   400	            return Err(invalid("invalid description: expected a non-empty string"));
   401	        }
   402	        if let Some(timeout) = args.timeout_ms {
   403	            if timeout == 0 {
   404	                return Err(invalid(format!(
   405	                    "invalid timeoutMs: expected a positive number, got {timeout}"
   406	                )));
   407	            }
   408	        }
   409	        if !advertised.escalation
   410	            && (args.sandbox_permissions.is_some()
   411	                || args
   412	                    .justification
   413	                    .as_deref()
   414	                    .is_some_and(|text| !javascript_trim(text).is_empty()))
   415	        {
   416	            return Err(invalid(
   417	                "sandbox_permissions and justification are not available in this composition (no sandboxing executor to escalate)",
   418	            ));
   419	        }
   420	        if !advertised.background && args.run_in_background {
   421	            return Err(invalid(
   422	                "run_in_background is disabled for this deployment (enableRunInBackground: false)",
   423	            ));
   424	        }
   425	        // Oracle: only a PRESENT sandbox_permissions repeating the effective mode
   426	        // skips pairing validation; an absent permissions argument still validates
   427	        // an orphan justification.
   428	        if args.sandbox_permissions.as_deref().is_some()
   429	            && args.sandbox_permissions.as_deref() == effective_mode
   430	        {
   431	            return Ok(());
   432	        }
   433	        let justification = if args.sandbox_permissions.is_none()
   434	            && args
   435	                .justification
   436	                .as_deref()
   437	                .is_some_and(|text| javascript_trim(text).is_empty())
   438	        {
   439	            None
   440	        } else {
   441	            args.justification.as_deref()
   442	        };
   443	        validate_escalation_args(args.sandbox_permissions.as_deref(), justification)
   444	    }
   445	
   446	    #[derive(Debug, Clone, PartialEq, Eq)]
   447	    pub struct CollectedOutput {
   448	        pub text: String,
   449	        pub truncated: bool,
   450	        pub spill_path: Option<PathBuf>,
   451	    }
   452	
   453	    #[derive(Debug, Clone, PartialEq, Eq)]
   454	    pub struct ShellSandboxInfo {
   455	        pub mode: String,
   456	        pub denied: bool,
   457	        pub runner_failed: bool,
   458	    }
   459	
   460	    #[derive(Debug, Clone, PartialEq, Eq)]
   461	    pub struct ShellRunResult {
   462	        pub stdout: CollectedOutput,
   463	        pub stderr: CollectedOutput,
   464	        pub exit_code: i32,
   465	        pub signal: Option<String>,
   466	        pub timed_out: bool,
   467	        pub timeout_ms: u64,
   468	        pub stopped: Option<String>,
   469	        pub sandbox: Option<ShellSandboxInfo>,
   470	    }
   471	
   472	    fn stream_text(output: &CollectedOutput) -> String {
   473	        if !output.truncated {
   474	            return output.text.clone();
   475	        }
   476	        format!(
   477	            "{}\n[output truncated; full output: {}]",
   478	            output.text,
   479	            output
   480	                .spill_path
   481	                .as_ref()
   482	                .map_or("(unavailable)".into(), |path| path.display().to_string())
   483	        )
   484	    }
   485	
   486	    pub fn sandbox_denial_marker(mode: &str) -> String {
   487	        format!("[sandbox: file access denied under {mode} mode]")
   488	    }
   489	
   490	    pub fn escalation_hint_marker(subject: &str) -> String {
   491	        format!(
   492	            "[sandbox: escalation available — retry this exact {subject} once with sandbox_permissions (the narrowest wider mode that suffices) + justification; the approval prompt asks the user]"
   493	        )
   494	    }
   495	
   496	    /// Shape one finished run into the exact text the model sees. Non-zero exits
   497	    /// are command results, not infrastructure errors; the final exit marker is
   498	    /// kept last because presentation parses it from the final line.
   499	    pub fn render_result(result: &ShellRunResult, escalation_modes: &[&str]) -> String {
   500	        let out = stream_text(&result.stdout);
   501	        let err = stream_text(&result.stderr);
   502	        let mut body = out;
   503	        if !err.is_empty() {
   504	            if !body.is_empty() && !body.ends_with('\n') {
   505	                body.push('\n');
   506	            }
   507	            body.push_str("[stderr]\n");
   508	            body.push_str(&err);
   509	        }
   510	        if body.is_empty() {
   511	            body = "(no output)".into();
   512	        }
   513	        let mut markers = Vec::new();
   514	        if let Some(sandbox) = &result.sandbox {
   515	            if sandbox.denied {
   516	                markers.push(sandbox_denial_marker(&sandbox.mode));
   517	                if !escalation_modes.is_empty() {
   518	                    markers.push(escalation_hint_marker("command"));
   519	                }
   520	            }
   521	        }
   522	        if result.timed_out {
   523	            markers.push(format!("[timed out after {}ms]", result.timeout_ms));
   524	        }
   525	        if let Some(stopped) = &result.stopped {
   526	            markers.push(format!("[stopped: {stopped}]"));
   527	        }
   528	        if let Some(signal) = &result.signal {
   529	            markers.push(format!("[killed by signal: {signal}]"));
   530	        } else if result.exit_code != 0 {
   531	            markers.push(format!("[exit code: {}]", result.exit_code));
   532	        }
   533	        if markers.is_empty() {
   534	            return body;
   535	        }
   536	        if !body.ends_with('\n') {
   537	            body.push('\n');
   538	        }
   539	        body + &markers.join("\n")
   540	    }
   541	
   542	    pub fn render_promoted(job_id: &str, timeout_ms: u64, output: &str) -> String {
   543	        let mut body = if output.is_empty() {
   544	            String::new()
   545	        } else if output.ends_with('\n') {
   546	            output.to_owned()
   547	        } else {
   548	            format!("{output}\n")
   549	        };
   550	        body.push_str(&format!(
   551	            "[still running after {timeout_ms}ms; moved to background job {job_id}]"
   552	        ));
   553	        body
   554	    }
   555	
   556	    pub fn render_job_read(
   557	        delta: &str,
   558	        lossy: bool,
   559	        spill_paths: &[PathBuf],
   560	        sandbox: Option<&ShellSandboxInfo>,
   561	        escalation_modes: &[&str],
   562	    ) -> String {
   563	        let mut notices = Vec::new();
   564	        if lossy {
   565	            let paths = if spill_paths.is_empty() {
   566	                "(unavailable)".into()
   567	            } else {
   568	                spill_paths
   569	                    .iter()
   570	                    .map(|path| path.display().to_string())
   571	                    .collect::<Vec<_>>()
   572	                    .join(", ")
   573	            };
   574	            notices.push(format!(
   575	                "[some output was dropped from memory; full output: {paths}]"
   576	            ));
   577	        }
   578	        if let Some(sandbox) = sandbox {
   579	            if sandbox.runner_failed {
   580	                notices.push(format!("[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]", sandbox.mode));
   581	            } else if sandbox.denied {
   582	                notices.push(sandbox_denial_marker(&sandbox.mode));
   583	                if !escalation_modes.is_empty() {
   584	                    notices.push(escalation_hint_marker("command"));
   585	                }
   586	            }
   587	        }
   588	        if notices.is_empty() {
   589	            return delta.into();
   590	        }
   591	        format!(
   592	            "{}{}{}",
   593	            delta,
   594	            if !delta.is_empty() && !delta.ends_with('\n') {
   595	                "\n"
   596	            } else {
   597	                ""
   598	            },
   599	            notices.join("\n")
   600	        )
   601	    }
   602	
   603	    #[derive(Debug, Clone, PartialEq, Eq)]
   604	    pub enum ParsedExitStatus {
   605	        Exit { body: String, exit_code: i32 },
   606	        Signal { body: String, signal: String },
   607	    }
   608	
   609	    /// Inverse of the render marker contract. A marker counts only when it is the
   610	    /// final line and preceded by a newline, exactly as in the TypeScript Host.
   611	    pub fn parse_exit_status(text: &str) -> ParsedExitStatus {
   612	        if let Some(line) = text.rsplit('\n').next() {
   613	            if let Some(signal) = line
   614	                .strip_prefix("[killed by signal: ")
   615	                .and_then(|line| line.strip_suffix(']'))
   616	            {
   617	                if !signal.is_empty() && !signal.contains(['\n', ']']) {
   618	                    let index = text.len() - line.len() - 1;
   619	                    if text.as_bytes().get(index) == Some(&b'\n') {
   620	                        return ParsedExitStatus::Signal {
   621	                            body: text[..index].into(),
   622	                            signal: signal.into(),
   623	                        };
   624	                    }
   625	                }
   626	            }
   627	            if let Some(code) = line
   628	                .strip_prefix("[exit code: ")
   629	                .and_then(|line| line.strip_suffix(']'))
   630	                .and_then(|line| line.parse::<i32>().ok())
   631	            {
   632	                let index = text.len() - line.len() - 1;
   633	                if text.as_bytes().get(index) == Some(&b'\n') {
   634	                    return ParsedExitStatus::Exit {
   635	                        body: text[..index].into(),
   636	                        exit_code: code,
   637	                    };
   638	                }
   639	            }
   640	        }
   641	        ParsedExitStatus::Exit {
   642	            body: text.into(),
   643	            exit_code: 0,
   644	        }
   645	    }
   646	
   647	    fn tail_bytes(bytes: &[u8], cap: usize) -> (String, bool) {
   648	        if bytes.len() <= cap {
   649	            return (String::from_utf8_lossy(bytes).into_owned(), false);
   650	        }
   651	        let mut start = bytes.len() - cap;
   652	        while start < bytes.len() && !std::str::from_utf8(&bytes[start..]).is_ok() {
   653	            start += 1;
   654	        }
   655	        (String::from_utf8_lossy(&bytes[start..]).into_owned(), true)
   656	    }
   657	
   658	    fn status_signal(status: ExitStatus) -> Option<String> {
   659	        #[cfg(unix)]
   660	        {
   661	            use std::os::unix::process::ExitStatusExt;
   662	            status.signal().map(|signal| format!("{signal}"))
   663	        }
   664	        #[cfg(not(unix))]
   665	        {
   666	            let _ = status;
   667	            None
   668	        }
   669	    }
   670	
   671	    /// Run one foreground command. stdout/stderr are drained concurrently so a
   672	    /// noisy process cannot deadlock on full pipes. The retained stream is the
   673	    /// final bytes, matching the model contract's tail-truncation behavior.
   674	    pub fn run_foreground(
   675	        command: &str,
   676	        workdir: Option<&Path>,
   677	        timeout_ms: u64,
   678	    ) -> std::io::Result<ShellRunResult> {
   679	        let mut process = Command::new(SHELL_PROGRAM);
   680	        process.args(["-c", command]);
   681	        if let Some(workdir) = workdir {
   682	            process.current_dir(workdir);
   683	        }
   684	        let mut child = process
   685	            .stdin(Stdio::null())
   686	            .stdout(Stdio::piped())
   687	            .stderr(Stdio::piped())
   688	            .spawn()?;
   689	        let mut stdout = child.stdout.take().expect("piped stdout");
   690	        let mut stderr = child.stderr.take().expect("piped stderr");
   691	        let out_reader = thread::spawn(move || {
   692	            let mut bytes = Vec::new();
   693	            let _ = stdout.read_to_end(&mut bytes);
   694	            bytes
   695	        });
   696	        let err_reader = thread::spawn(move || {
   697	            let mut bytes = Vec::new();
   698	            let _ = stderr.read_to_end(&mut bytes);
   699	            bytes
   700	        });
   701	        let start = Instant::now();
   702	        let timeout = Duration::from_millis(timeout_ms);
   703	        let mut timed_out = false;
   704	        let status = loop {
   705	            if let Some(status) = child.try_wait()? {
   706	                break status;
   707	            }
   708	            if start.elapsed() >= timeout {
   709	                timed_out = true;
   710	                let _ = child.kill();
   711	                break child.wait()?;
   712	            }
   713	            thread::sleep(Duration::from_millis(10));
   714	        };
   715	        let stdout_bytes = out_reader.join().unwrap_or_default();
   716	        let stderr_bytes = err_reader.join().unwrap_or_default();
   717	        let (stdout_text, stdout_truncated) = tail_bytes(&stdout_bytes, OUTPUT_TAIL_BYTES);
   718	        let (stderr_text, stderr_truncated) = tail_bytes(&stderr_bytes, OUTPUT_TAIL_BYTES);
   719	        Ok(ShellRunResult {
   720	            stdout: CollectedOutput {
   721	                text: stdout_text,
   722	                truncated: stdout_truncated,
   723	                spill_path: None,
   724	            },
   725	            stderr: CollectedOutput {
   726	                text: stderr_text,
   727	                truncated: stderr_truncated,
   728	                spill_path: None,
   729	            },
   730	            exit_code: status.code().unwrap_or(if status_signal(status).is_some() {
   731	                -1
   732	            } else {
   733	                1
   734	            }),
   735	            signal: status_signal(status),
   736	            timed_out,
   737	            timeout_ms,
   738	            stopped: None,
   739	            sandbox: None,
   740	        })
   741	    }
   742	
   743	    pub fn execute_and_render(
   744	        args: &ShellToolArgs,
   745	        effective_mode: Option<&str>,
   746	        advertised: AdvertisedArgs,
   747	    ) -> Result<String, ToolArgsError> {
   748	        validate_args(args, effective_mode, advertised)?;
   749	        let timeout = args
   750	            .timeout_ms
   751	            .unwrap_or(DEFAULT_TIMEOUT_MS)
   752	            .min(MAX_TIMEOUT_MS);
   753	        match run_foreground(&args.command, args.workdir.as_deref(), timeout) {
   754	            Ok(result) => Ok(render_result(&result, &[])),
   755	            Err(error) => Ok(format!(
   756	                "(no output)\n[exit code: 1]\n[stderr]\nfailed to start {SHELL_PROGRAM}: {error}"
   757	            )),
   758	        }
   759	    }
   760	
   761	    #[derive(Debug, Clone, PartialEq, Eq)]
   762	    pub enum CallView {
   763	        Terminal {
   764	            title: String,
   765	            description: String,
   766	            cwd: Option<PathBuf>,
   767	        },
   768	        Generic {
   769	            title: String,
   770	            raw_input: String,
   771	            content: String,
   772	        },
   773	    }
   774	
   775	    pub fn present_call(args: &ShellToolArgs) -> CallView {
   776	        if args.run_in_background {
   777	            CallView::Generic {
   778	                title: args.command.clone(),
   779	                raw_input: args.command.clone(),
   780	                content: args.description.clone(),
   781	            }
   782	        } else {
   783	            CallView::Terminal {
   784	                title: args.command.clone(),
   785	                description: args.description.clone(),
   786	                cwd: args.workdir.clone(),
   787	            }
   788	        }
   789	    }
   790	
   791	    #[cfg(test)]
   792	    mod tests {
   793	        use super::*;
   794	
   795	        #[test]
   796	        fn renders_stdout_stderr_and_exit_marker_in_order() {
   797	            let result = ShellRunResult {
   798	                stdout: CollectedOutput {
   799	                    text: "out\n".into(),
   800	                    truncated: false,
   801	                    spill_path: None,
   802	                },
   803	                stderr: CollectedOutput {
   804	                    text: "err\n".into(),
   805	                    truncated: false,
   806	                    spill_path: None,
   807	                },
   808	                exit_code: 7,
   809	                signal: None,
   810	                timed_out: false,
   811	                timeout_ms: 1,
   812	                stopped: None,
   813	                sandbox: None,
   814	            };
   815	            assert_eq!(
   816	                render_result(&result, &[]),
   817	                "out\n[stderr]\nerr\n[exit code: 7]"
   818	            );
   819	        }
   820	
   821	        #[test]
   822	        fn parses_only_final_exit_marker() {
   823	            assert_eq!(
   824	                parse_exit_status("body\n[exit code: 3]"),
   825	                ParsedExitStatus::Exit {
   826	                    body: "body".into(),
   827	                    exit_code: 3
   828	                }
   829	            );
   830	            assert_eq!(
   831	                parse_exit_status("body[exit code: 3]"),
   832	                ParsedExitStatus::Exit {
   833	                    body: "body[exit code: 3]".into(),
   834	                    exit_code: 0
   835	                }
   836	            );
   837	        }
   838	
   839	        fn args_with(permissions: Option<&str>, justification: Option<&str>) -> ShellToolArgs {
   840	            ShellToolArgs {
   841	                command: "printf ok".into(),
   842	                description: "Print ok".into(),
   843	                timeout_ms: None,
   844	                workdir: None,
   845	                run_in_background: false,
   846	                sandbox_permissions: permissions.map(str::to_owned),
   847	                justification: justification.map(str::to_owned),
   848	            }
   849	        }
   850	
   851	        const ADVERTISED: AdvertisedArgs = AdvertisedArgs {
   852	            escalation: true,
   853	            background: true,
   854	        };
   855	
   856	        /// Oracle matrix for `validateBashArgs` escalation scoping: the
   857	        /// effective-mode repeat exemption, the blank-orphan normalization,
   858	        /// and the exact pairing failure texts.
   859	        #[test]
   860	        fn escalation_validation_matches_the_oracle_matrix() {
   861	            // Repeating the effective mode needs no justification at all.
   862	            assert!(
   863	                validate_args(
   864	                    &args_with(Some("workspace-write"), None),
   865	                    Some("workspace-write"),
   866	                    ADVERTISED
   867	                )
   868	                .is_ok()
   869	            );
   870	            // A blank orphan justification is normalized away and tolerated.
   871	            assert!(
   872	                validate_args(&args_with(None, Some("   ")), Some("workspace-write"), ADVERTISED)
   873	                    .is_ok()
   874	            );
   875	            // An unknown mode VALUE passes argument validation: width is an
   876	            // execution-time check inside approveEscalation.
   877	            assert!(
   878	                validate_args(
   879	                    &args_with(Some("nonsense-mode"), Some("reason")),
   880	                    Some("workspace-write"),
   881	                    ADVERTISED
   882	                )
   883	                .is_ok()
   884	            );
   885	            // Neither argument present: nothing to pair.
   886	            assert!(
   887	                validate_args(&args_with(None, None), Some("workspace-write"), ADVERTISED).is_ok()
   888	            );
   889	
   890	            let cases: [(Option<&str>, Option<&str>, &str); 3] = [
   891	                (
   892	                    Some("danger-full-access"),
   893	                    None,
   894	                    "invalid escalation: sandbox_permissions requires a justification",
   895	                ),
   896	                (
   897	                    None,
   898	                    Some("orphan reason"),
   899	                    "invalid escalation: justification is only valid together with sandbox_permissions",
   900	                ),
   901	                (
   902	                    Some("danger-full-access"),
   903	                    Some("  \u{00a0} "),
   904	                    "invalid justification: expected a non-empty sentence",
   905	                ),
   906	            ];
   907	            for (permissions, justification, message) in cases {
   908	                let error = validate_args(
   909	                    &args_with(permissions, justification),
   910	                    Some("workspace-write"),
   911	                    ADVERTISED,
   912	                )
   913	                .expect_err("pairing violation must fail");
   914	                assert_eq!(error.0.len(), 1, "oracle validation fails fast");
   915	                assert_eq!(error.0[0], message);
   916	            }
   917	        }
   918	
   919	        #[test]
   920	        fn validates_nonempty_command_and_description() {
   921	            let args = ShellToolArgs {
   922	                command: " ".into(),
   923	                description: "x".into(),
   924	                timeout_ms: None,
   925	                workdir: None,
   926	                run_in_background: false,
   927	                sandbox_permissions: None,
   928	                justification: None,
   929	            };
   930	            assert!(
   931	                validate_args(
   932	                    &args,
   933	                    None,
   934	                    AdvertisedArgs {
   935	                        escalation: false,
   936	                        background: true
   937	                    }
   938	                )
   939	                .is_err()
   940	            );
   941	        }
   942	    }
   943	}
   944	
   945	pub use native::*;
