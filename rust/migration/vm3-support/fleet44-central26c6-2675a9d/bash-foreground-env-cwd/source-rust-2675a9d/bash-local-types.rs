# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/shell/bash-local/src/units/u110b/types.rs lines 1-130
     1	use dsh_subprocess_subprocess::CancellationToken;
     2	use std::collections::BTreeMap;
     3	use std::path::PathBuf;
     4	
     5	/// Model-friendly environment overrides. Explicit caller entries and managed
     6	/// harness entries layer after these values.
     7	pub const ENV_OVERRIDES: [(&str, &str); 4] = [
     8	    ("NO_COLOR", "1"),
     9	    ("TERM", "dumb"),
    10	    ("PAGER", "cat"),
    11	    ("GIT_PAGER", "cat"),
    12	];
    13	
    14	pub type Environment = BTreeMap<String, String>;
    15	
    16	#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    17	pub enum ShellExpiryPolicy {
    18	    #[default]
    19	    Kill,
    20	    None,
    21	}
    22	
    23	/// Caller-owned execution request before executor-owned defaults and caps.
    24	#[derive(Debug, Clone, Default)]
    25	pub struct ShellExecRequest {
    26	    pub command: String,
    27	    pub workdir: Option<PathBuf>,
    28	    pub timeout_ms: Option<f64>,
    29	    pub on_expiry: Option<ShellExpiryPolicy>,
    30	    pub stdout_max_bytes: Option<f64>,
    31	    pub signal: Option<CancellationToken>,
    32	    pub stdin: Option<String>,
    33	    pub env: Option<Environment>,
    34	    pub dsh_env: Option<Environment>,
    35	    pub sandbox_policy: Option<String>,
    36	}
    37	
    38	/// Fully resolved execution settings passed to `execute`.
    39	#[derive(Debug, Clone)]
    40	pub struct ShellExecSpec {
    41	    pub command: String,
    42	    pub workdir: PathBuf,
    43	    pub timeout_ms: f64,
    44	    pub on_expiry: ShellExpiryPolicy,
    45	    pub stdout_max_bytes: f64,
    46	    pub signal: Option<CancellationToken>,
    47	    pub stdin: Option<String>,
    48	    pub env: Option<Environment>,
    49	    pub dsh_env: Option<Environment>,
    50	    pub sandbox_policy: Option<String>,
    51	}
    52	
    53	/// One bounded stream projection. `text` uses UTF-8 replacement semantics in
    54	/// the same way Node's `Buffer.toString('utf8')` does for invalid input.
    55	#[derive(Debug, Clone, Default, PartialEq, Eq)]
    56	pub struct CollectedOutput {
    57	    pub text: String,
    58	    pub truncated: bool,
    59	    pub spill_path: Option<PathBuf>,
    60	}
    61	
    62	/// Incremental or offset read over one captured stream.
    63	#[derive(Debug, Clone, Default, PartialEq, Eq)]
    64	pub struct OutputRead {
    65	    pub text: String,
    66	    pub next_offset: u64,
    67	    pub lossy: bool,
    68	    pub spill_path: Option<PathBuf>,
    69	}
    70	
    71	#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    72	pub enum ShellProcessStatus {
    73	    #[default]
    74	    Running,
    75	    Completed,
    76	    Killed,
    77	}
    78	
    79	impl ShellProcessStatus {
    80	    pub fn as_str(self) -> &'static str {
    81	        match self {
    82	            Self::Running => "running",
    83	            Self::Completed => "completed",
    84	            Self::Killed => "killed",
    85	        }
    86	    }
    87	}
    88	
    89	/// One incremental shell output read. Stderr appears in a marked section.
    90	#[derive(Debug, Clone, Default, PartialEq, Eq)]
    91	pub struct ShellProcessRead {
    92	    pub delta: String,
    93	    pub lossy: bool,
    94	    pub stdout_spill_path: Option<PathBuf>,
    95	    pub stderr_spill_path: Option<PathBuf>,
    96	}
    97	
    98	/// Final foreground projection. Infrastructure failures reject `result()`;
    99	/// nonzero exits, timeout kills, and abort kills resolve here.
   100	#[derive(Debug, Clone, PartialEq)]
   101	pub struct ShellRunResult {
   102	    pub exit_code: Option<i32>,
   103	    /// Native signal number on Unix; `None` on platforms without signal detail.
   104	    pub signal: Option<i32>,
   105	    pub timed_out: bool,
   106	    pub aborted: bool,
   107	    pub timeout_ms: f64,
   108	    pub stdout: CollectedOutput,
   109	    pub stderr: CollectedOutput,
   110	}
   111	
   112	/// Process exit facts reported by a subprocess provider.
   113	#[derive(Debug, Clone, Default, PartialEq, Eq)]
   114	pub struct SubprocessOutcome {
   115	    pub exit_code: Option<i32>,
   116	    pub signal: Option<i32>,
   117	    /// Output pipes were still open when the post-exit drain grace elapsed.
   118	    pub drain_expired: bool,
   119	}
