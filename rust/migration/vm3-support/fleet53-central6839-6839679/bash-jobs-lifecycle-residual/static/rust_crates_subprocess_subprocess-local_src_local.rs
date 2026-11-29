     1	use dsh_subprocess_subprocess::{
     2	    CancellationToken, ExecutionProvider, OutputChunk, OutputRead, OutputStream, OutputTail,
     3	    ProcessOutcome, ProcessOutputHandle, ProcessWait, RunningProcess, SpawnSpec, StopReason,
     4	};
     5	use std::io;
     6	use std::process::{ExitStatus, Stdio};
     7	use std::sync::{Arc, Mutex};
     8	use std::time::{Duration, Instant};
     9	use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
    10	use tokio::process::{Child, Command};
    11	use tokio::sync::broadcast;
    12	use tokio::task::JoinHandle;
    13	
    14	const CHUNK_SIZE: usize = 8192;
    15	const EVENT_CAPACITY: usize = 32;
    16	
    17	/// An unconfined local provider. Unix stop requests kill the child's process
    18	/// group immediately; other platforms stop the direct child only.
    19	#[derive(Default)]
    20	pub struct LocalExecutionProvider;
    21	
    22	impl ExecutionProvider for LocalExecutionProvider {
    23	    fn spawn(&self, spec: SpawnSpec) -> io::Result<Box<dyn RunningProcess>> {
    24	        let runtime = tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
    25	        let killed = CancellationToken::default();
    26	        let stopped = first_stop(&spec.cancellation, &killed, spec.deadline);
    27	        let child = if stopped.is_some() {
    28	            None
    29	        } else {
    30	            let mut command = Command::new(&spec.program);
    31	            command
    32	                .args(&spec.args)
    33	                .current_dir(&spec.cwd)
    34	                .env_clear()
    35	                .envs(&spec.env)
    36	                .stdin(if spec.stdin.is_some() {
    37	                    Stdio::piped()
    38	                } else {
    39	                    Stdio::null()
    40	                })
    41	                .stdout(Stdio::piped())
    42	                .stderr(Stdio::piped())
    43	                .kill_on_drop(true);
    44	            #[cfg(unix)]
    45	            command.process_group(0);
    46	            Some(command.spawn()?)
    47	        };
    48	
    49	        let id = child.as_ref().and_then(Child::id);
    50	        let tails = Arc::new(Mutex::new(Tails {
    51	            stdout: OutputTail::new(spec.stdout_limit),
    52	            stderr: OutputTail::new(spec.stderr_limit),
    53	        }));
    54	        let (events, listen) = broadcast::channel(EVENT_CAPACITY);
    55	        let done = runtime.spawn(supervise(
    56	            child,
    57	            spec,
    58	            stopped,
    59	            killed.clone(),
    60	            tails.clone(),
    61	            events,
    62	        ));
    63	        Ok(Box::new(LocalProcess {
    64	            id,
    65	            killed,
    66	            tails,
    67	            listen: Some(listen),
    68	            done,
    69	        }))
    70	    }
    71	}
    72	
    73	struct Tails {
    74	    stdout: OutputTail,
    75	    stderr: OutputTail,
    76	}
    77	
    78	impl Tails {
    79	    fn get(&mut self, stream: OutputStream) -> &mut OutputTail {
    80	        match stream {
    81	            OutputStream::Stdout => &mut self.stdout,
    82	            OutputStream::Stderr => &mut self.stderr,
    83	        }
    84	    }
    85	}
    86	
    87	struct LocalProcess {
    88	    id: Option<u32>,
    89	    killed: CancellationToken,
    90	    tails: Arc<Mutex<Tails>>,
    91	    listen: Option<broadcast::Receiver<OutputChunk>>,
    92	    done: JoinHandle<io::Result<ProcessOutcome>>,
    93	}
    94	
    95	struct LocalOutputHandle {
    96	    tails: Arc<Mutex<Tails>>,
    97	}
    98	
    99	impl ProcessOutputHandle for LocalOutputHandle {
   100	    fn read_output(&self, stream: OutputStream, offset: u64) -> OutputRead {
   101	        self.tails.lock().unwrap().get(stream).read_from(offset)
   102	    }
   103	}
   104	
   105	impl RunningProcess for LocalProcess {
   106	    fn id(&self) -> Option<u32> {
   107	        self.id
   108	    }
   109	
   110	    fn kill(&self) {
   111	        self.killed.cancel();
   112	    }
   113	
   114	    fn read_output(&self, stream: OutputStream, offset: u64) -> OutputRead {
   115	        self.tails.lock().unwrap().get(stream).read_from(offset)
   116	    }
   117	
   118	    fn output_handle(&self) -> Option<Arc<dyn ProcessOutputHandle>> {
   119	        Some(Arc::new(LocalOutputHandle {
   120	            tails: self.tails.clone(),
   121	        }))
   122	    }
   123	
   124	    fn take_events(&mut self) -> Option<broadcast::Receiver<OutputChunk>> {
   125	        self.listen.take()
   126	    }
   127	
   128	    fn wait(mut self: Box<Self>) -> ProcessWait {
   129	        Box::pin(async move { (&mut self.done).await.map_err(io::Error::other)? })
   130	    }
   131	}
   132	
   133	impl Drop for LocalProcess {
   134	    fn drop(&mut self) {
   135	        self.kill();
   136	    }
   137	}
   138	
   139	fn first_stop(
   140	    cancellation: &CancellationToken,
   141	    killed: &CancellationToken,
   142	    deadline: Option<Instant>,
   143	) -> Option<StopReason> {
   144	    [
   145	        (cancellation.cancelled_at(), StopReason::Cancelled),
   146	        (killed.cancelled_at(), StopReason::Killed),
   147	        (
   148	            deadline.filter(|time| *time <= Instant::now()),
   149	            StopReason::TimedOut,
   150	        ),
   151	    ]
   152	    .into_iter()
   153	    .filter_map(|(time, reason)| Some((time?, reason)))
   154	    .min_by_key(|(time, _)| *time)
   155	    .map(|(_, reason)| reason)
   156	}
   157	
   158	async fn sleep_until(deadline: Option<Instant>) {
   159	    match deadline {
   160	        Some(time) => tokio::time::sleep_until(time.into()).await,
   161	        None => std::future::pending().await,
   162	    }
   163	}
   164	
   165	async fn stop_requested(spec: &SpawnSpec, killed: &CancellationToken) -> StopReason {
   166	    tokio::select! {
   167	        _ = spec.cancellation.cancelled() => {}
   168	        _ = killed.cancelled() => {}
   169	        _ = sleep_until(spec.deadline) => {}
   170	    }
   171	    first_stop(&spec.cancellation, killed, spec.deadline).expect("a stop was observed")
   172	}
   173	
   174	fn stop_child(child: &mut Child) -> io::Result<()> {
   175	    #[cfg(unix)]
   176	    if let Some(group) = child
   177	        .id()
   178	        .and_then(|id| rustix::process::Pid::from_raw(id as i32))
   179	    {
   180	        use rustix::io::Errno;
   181	        use rustix::process::{Signal, kill_process_group};
   182	        match kill_process_group(group, Signal::KILL) {
   183	            Ok(()) => return Ok(()),
   184	            Err(Errno::SRCH) => {}
   185	            Err(error) => return Err(error.into()),
   186	        }
   187	    }
   188	    child.start_kill()
   189	}
   190	
   191	fn drain_deadline(grace: Duration) -> io::Result<Instant> {
   192	    Instant::now().checked_add(grace).ok_or_else(|| {
   193	        io::Error::new(
   194	            io::ErrorKind::InvalidInput,
   195	            "output drain deadline overflow",
   196	        )
   197	    })
   198	}
   199	
   200	async fn read(pipe: &mut (impl AsyncRead + Unpin), chunk: &mut [u8]) -> io::Result<usize> {
   201	    loop {
   202	        match pipe.read(chunk).await {
   203	            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
   204	            result => return result,
   205	        }
   206	    }
   207	}
   208	
   209	fn emit(
   210	    tails: &Mutex<Tails>,
   211	    events: &broadcast::Sender<OutputChunk>,
   212	    stream: OutputStream,
   213	    bytes: &[u8],
   214	) {
   215	    let offset = tails.lock().unwrap().get(stream).push(bytes);
   216	    if events.receiver_count() > 0 {
   217	        let _ = events.send(OutputChunk {
   218	            stream,
   219	            offset,
   220	            bytes: bytes.to_vec(),
   221	        });
   222	    }
   223	}
   224	
   225	async fn supervise(
   226	    child: Option<Child>,
   227	    mut spec: SpawnSpec,
   228	    stopped: Option<StopReason>,
   229	    killed: CancellationToken,
   230	    tails: Arc<Mutex<Tails>>,
