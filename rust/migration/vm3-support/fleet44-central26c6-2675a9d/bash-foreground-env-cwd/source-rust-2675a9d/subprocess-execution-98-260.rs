    98	    pub fn read_from(&self, offset: u64) -> OutputRead {
    99	        let start = self.total - self.bytes.len() as u64;
   100	        let index = offset.clamp(start, self.total) - start;
   101	        OutputRead {
   102	            bytes: self.bytes.iter().skip(index as usize).copied().collect(),
   103	            next_offset: self.total,
   104	            lossy: offset < start,
   105	        }
   106	    }
   107	}
   108	
   109	#[derive(Debug, Clone)]
   110	pub struct SpawnSpec {
   111	    pub program: OsString,
   112	    pub args: Vec<OsString>,
   113	    pub cwd: PathBuf,
   114	    /// Explicit environment only. Include a PATH when launching via PATH lookup.
   115	    pub env: BTreeMap<OsString, OsString>,
   116	    pub stdin: Option<Vec<u8>>,
   117	    pub stdout_limit: usize,
   118	    pub stderr_limit: usize,
   119	    pub drain_grace: Duration,
   120	    pub cancellation: CancellationToken,
   121	    pub deadline: Option<Instant>,
   122	}
   123	
   124	#[derive(Debug, Default, PartialEq, Eq)]
   125	pub struct ProcessOutcome {
   126	    pub exit_code: Option<i32>,
   127	    /// Native signal number on Unix.
   128	    pub signal: Option<i32>,
   129	    pub stopped: Option<StopReason>,
   130	    /// A pipe was still open at the post-exit drain deadline.
   131	    pub drain_expired: bool,
   132	    pub stdout: OutputRead,
   133	    pub stderr: OutputRead,
   134	}
   135	
   136	pub type ProcessWait = Pin<Box<dyn Future<Output = io::Result<ProcessOutcome>> + Send>>;
   137	
   138	pub trait ProcessOutputHandle: Send + Sync {
   139	    fn read_output(&self, stream: OutputStream, offset: u64) -> OutputRead;
   140	}
   141	
   142	pub trait RunningProcess: Send {
   143	    fn id(&self) -> Option<u32>;
   144	    fn kill(&self);
   145	    fn read_output(&self, stream: OutputStream, offset: u64) -> OutputRead;
   146	    fn output_handle(&self) -> Option<std::sync::Arc<dyn ProcessOutputHandle>> {
   147	        None
   148	    }
   149	    /// One bounded live listener. On lag, resync using the streams' byte offsets.
   150	    fn take_events(&mut self) -> Option<broadcast::Receiver<OutputChunk>>;
   151	    fn wait(self: Box<Self>) -> ProcessWait;
   152	}
   153	
   154	pub trait ExecutionProvider: Send + Sync {
   155	    fn spawn(&self, spec: SpawnSpec) -> io::Result<Box<dyn RunningProcess>>;
   156	}
   157	
   158	#[cfg(test)]
   159	mod tests {
   160	    use super::*;
   161	
   162	    #[test]
   163	    fn tail_retains_exact_bytes_across_chunks_and_reports_independent_offsets() {
   164	        let mut tail = OutputTail::new(4);
   165	        assert_eq!(tail.push(b"abc"), 0);
   166	        assert_eq!(tail.push(b"de"), 3);
   167	        assert_eq!(
   168	            tail.read_from(0),
   169	            OutputRead {
   170	                bytes: b"bcde".to_vec(),
   171	                next_offset: 5,
   172	                lossy: true
   173	            }
   174	        );
   175	        assert_eq!(tail.read_from(4).bytes, b"e");
   176	        assert!(!tail.read_from(4).lossy);
   177	        assert!(tail.read_from(99).bytes.is_empty());
   178	        tail.push(b"012345");
   179	        assert_eq!(tail.read_from(5).bytes, b"2345");
   180	        let mut disabled = OutputTail::new(0);
   181	        disabled.push(b"x");
   182	        assert_eq!(
   183	            disabled.read_from(0),
   184	            OutputRead {
   185	                bytes: vec![],
   186	                next_offset: 1,
   187	                lossy: true
   188	            }
   189	        );
   190	    }
   191	}
