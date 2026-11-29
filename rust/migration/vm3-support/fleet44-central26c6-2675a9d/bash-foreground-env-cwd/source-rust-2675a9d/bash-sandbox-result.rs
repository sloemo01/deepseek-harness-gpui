# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs lines 640-720
   640	    }
   641	}
   642	
   643	/// Fully-resolved execution settings. `sandbox_policy` is always complete.
   644	#[derive(Debug, Clone)]
   645	pub struct BashExecSpec {
   646	    pub command: String,
   647	    pub workdir: PathBuf,
   648	    pub timeout: Duration,
   649	    pub on_expiry: ExpiryPolicy,
   650	    pub stdout_max_bytes: usize,
   651	    pub cancellation: CancellationToken,
   652	    pub stdin: Option<Vec<u8>>,
   653	    pub env: BTreeMap<OsString, OsString>,
   654	    pub sandbox_policy: SandboxExecutionPolicy,
   655	}
   656	
   657	impl BashExecSpec {
   658	    pub fn timeout(&self) -> Duration {
   659	        self.timeout
   660	    }
   661	}
   662	
   663	/// Final captured stream in the model-facing shape.
   664	#[derive(Debug, Clone, Default, PartialEq, Eq)]
   665	pub struct CollectedOutput {
   666	    pub text: String,
   667	    pub truncated: bool,
   668	}
   669	
   670	/// Settled foreground result.
   671	#[derive(Debug, Clone, PartialEq, Eq)]
   672	pub struct BashRunResult {
   673	    pub exit_code: Option<i32>,
   674	    /// Native signal number on Unix.
   675	    pub signal: Option<i32>,
   676	    pub timed_out: bool,
   677	    pub aborted: bool,
   678	    pub timeout: Duration,
   679	    pub stdout: CollectedOutput,
   680	    pub stderr: CollectedOutput,
   681	    pub sandbox: Option<ShellSandboxInfo>,
   682	}
   683	
   684	impl BashRunResult {
   685	    pub fn timeout_ms(&self) -> u128 {
   686	        self.timeout.as_millis()
   687	    }
   688	}
   689	
   690	/// One consuming incremental output read.
   691	#[derive(Debug, Clone, Default, PartialEq, Eq)]
   692	pub struct ShellProcessRead {
   693	    pub delta: String,
   694	    pub lossy: bool,
   695	}
   696	
   697	/// Sandbox-aware bash executor with per-call policies and per-process facts.
   698	pub struct SandboxBashExecutor {
   699	    config: ShellConfig,
   700	    default_policy: SandboxExecutionPolicy,
   701	    sandbox: Arc<dyn AsyncBashSandboxProvider>,
   702	    subprocess: Arc<dyn ExecutionProvider>,
   703	}
   704	
   705	impl SandboxBashExecutor {
   706	    pub fn new(
   707	        config: ShellConfig,
   708	        default_policy: SandboxExecutionPolicy,
   709	        sandbox: Arc<dyn BashSandboxProvider>,
   710	        subprocess: Arc<dyn ExecutionProvider>,
   711	    ) -> Self {
   712	        Self::with_async_provider(
   713	            config,
   714	            default_policy,
   715	            Arc::new(SyncSandboxProviderAdapter { inner: sandbox }),
   716	            subprocess,
   717	        )
   718	    }
   719	
   720	    pub fn with_async_provider(
