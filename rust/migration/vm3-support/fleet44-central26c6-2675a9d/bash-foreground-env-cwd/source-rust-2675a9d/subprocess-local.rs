# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/subprocess/subprocess-local/src/local.rs lines 130-210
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
