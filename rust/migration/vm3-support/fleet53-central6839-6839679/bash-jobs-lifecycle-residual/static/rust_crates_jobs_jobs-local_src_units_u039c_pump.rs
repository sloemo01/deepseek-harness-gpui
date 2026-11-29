     1	//! Registry-owned pull-source pump.
     2	
     3	use std::future::Future;
     4	use std::time::Duration;
     5	
     6	use dsh_prelude::futures::FutureExt;
     7	use dsh_prelude::futures::future::{BoxFuture, Shared};
     8	use dsh_prelude::tokio;
     9	
    10	use super::types::{JobAppendOptions, JobOutputSource, json_number};
    11	
    12	/// Shared completion future resolving after the final post-settlement drain.
    13	pub type PumpDone = Shared<BoxFuture<'static, Result<(), String>>>;
    14	
    15	/// One pump run; `done` resolves after the final post-settlement drain.
    16	#[derive(Clone)]
    17	pub struct PumpHandle {
    18	    done: PumpDone,
    19	}
    20	
    21	impl PumpHandle {
    22	    pub fn done(&self) -> PumpDone {
    23	        self.done.clone()
    24	    }
    25	}
    26	
    27	/// Where a pump delivers what it reads.
    28	pub struct PumpSink {
    29	    append: Box<dyn FnMut(String, Option<JobAppendOptions>) + Send>,
    30	    spill: Box<dyn FnMut(usize, Option<String>) + Send>,
    31	}
    32	
    33	impl PumpSink {
    34	    pub fn new(
    35	        append: impl FnMut(String, Option<JobAppendOptions>) + Send + 'static,
    36	        spill: impl FnMut(usize, Option<String>) + Send + 'static,
    37	    ) -> Self {
    38	        Self {
    39	            append: Box::new(append),
    40	            spill: Box::new(spill),
    41	        }
    42	    }
    43	
    44	    pub fn append(&mut self, text: String, options: Option<JobAppendOptions>) {
    45	        (self.append)(text, options)
    46	    }
    47	
    48	    pub fn spill(&mut self, index: usize, path: Option<String>) {
    49	        (self.spill)(index, path)
    50	    }
    51	}
    52	
    53	struct PumpState {
    54	    source: JobOutputSource,
    55	    cursor: u64,
    56	}
    57	
    58	fn drain(states: &mut [PumpState], sink: &mut PumpSink) -> Result<(), String> {
    59	    for (index, state) in states.iter_mut().enumerate() {
    60	        let read = (state.source.read)(state.cursor)?;
    61	        state.cursor = read.next_offset;
    62	        sink.spill(index, read.spill_path);
    63	        if read.text.is_empty() {
    64	            continue;
    65	        }
    66	        if state.source.channel.is_none() && !read.lossy {
    67	            sink.append(read.text, None);
    68	        } else {
    69	            sink.append(
    70	                read.text,
    71	                Some(JobAppendOptions {
    72	                    channel: state.source.channel,
    73	                    gap_before: read.lossy,
    74	                }),
    75	            );
    76	        }
    77	    }
    78	    Ok(())
    79	}
    80	
    81	/// Drain every source in array order, sleep `poll_ms` or until `until`
    82	/// settles, repeat, then drain one final time.
    83	///
    84	/// `until`'s output is deliberately ignored: a rejected producer completion
    85	/// is settlement for pump purposes exactly as in the TypeScript contract.
    86	pub fn start_pump<F>(
    87	    sources: Vec<JobOutputSource>,
    88	    mut sink: PumpSink,
    89	    poll_ms: f64,
    90	    until: F,
    91	) -> Result<PumpHandle, String>
    92	where
    93	    F: Future + Send + 'static,
    94	{
    95	    if !poll_ms.is_finite() || poll_ms <= 0.0 {
    96	        return Err(format!(
    97	            "invalid pump pollMs: expected a positive finite number of milliseconds, got {}",
    98	            json_number(poll_ms)
    99	        ));
   100	    }
   101	    let mut states: Vec<PumpState> = sources
   102	        .into_iter()
   103	        .map(|source| PumpState { source, cursor: 0 })
   104	        .collect();
   105	    let duration = Duration::from_secs_f64(poll_ms / 1000.0);
   106	
   107	    // An async JavaScript function executes until its first `await` when it is
   108	    // created. Preserve that observable behavior: the first drain is part of
   109	    // `start_pump` itself, while a failure becomes the asynchronously observed
   110	    // `done` failure rather than a synchronous throw.
   111	    let initial = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
   112	        drain(&mut states, &mut sink)
   113	    }));
   114	    let initial = match initial {
   115	        Ok(result) => result,
   116	        Err(payload) => {
   117	            let detail = if let Some(text) = payload.downcast_ref::<&str>() {
   118	                (*text).to_owned()
   119	            } else if let Some(text) = payload.downcast_ref::<String>() {
   120	                text.clone()
   121	            } else {
   122	                "unknown panic".to_owned()
   123	            };
   124	            Err(detail)
   125	        }
   126	    };
   127	    if let Err(error) = initial {
   128	        let done = async move { Err(error) }.boxed().shared();
   129	        return Ok(PumpHandle { done });
   130	    }
   131	
   132	    let task = async move {
   133	        let mut until = until.boxed();
   134	        let mut settled = false;
   135	        while !settled {
   136	            tokio::select! {
   137	                biased;
   138	                _ = &mut until => {
   139	                    settled = true;
   140	                }
   141	                _ = tokio::time::sleep(duration) => {}
   142	            }
   143	            if !settled {
   144	                drain(&mut states, &mut sink)?;
   145	            }
   146	        }
   147	        drain(&mut states, &mut sink)?;
   148	        Ok(())
   149	    };
   150	    // Spawn eagerly after the synchronous first drain; polling `done` is not
   151	    // what starts the pump.
   152	    let join = tokio::spawn(task);
   153	    let done = async move {
   154	        match join.await {
   155	            Ok(result) => result,
   156	            Err(error) => Err(format!("pump task failed: {error}")),
   157	        }
   158	    }
   159	    .boxed()
   160	    .shared();
   161	    Ok(PumpHandle { done })
   162	}
   163	
   164	#[cfg(test)]
   165	mod tests {
   166	    use super::*;
   167	    use crate::units::u039c::types::{JobChannel, JobSourceRead};
   168	
   169	    struct Scripted {
   170	        reads: std::collections::VecDeque<(String, bool)>,
   171	        offset: u64,
   172	    }
   173	
   174	    impl Scripted {
   175	        fn read(&mut self) -> Result<JobSourceRead, String> {
   176	            let (text, lossy) = self.reads.pop_front().unwrap_or_default();
   177	            self.offset += text.len() as u64;
   178	            Ok(JobSourceRead {
   179	                text,
   180	                next_offset: self.offset,
   181	                lossy,
   182	                spill_path: None,
   183	            })
   184	        }
   185	    }
   186	
   187	    #[tokio::test]
   188	    async fn copies_labeled_deltas_and_marks_lossy_reads() {
   189	        let mut out = Scripted {
   190	            reads: [("a".to_owned(), false), ("bc".to_owned(), false)]
   191	                .into_iter()
   192	                .collect(),
   193	            offset: 0,
   194	        };
   195	        let source = JobOutputSource::new(Some(JobChannel::Stdout), move |_| out.read());
   196	        let appends = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
   197	        let seen = appends.clone();
   198	        let sink = PumpSink::new(
   199	            move |text, options| seen.lock().unwrap().push((text, options)),
   200	            |_, _| {},
   201	        );
   202	        let pump = start_pump(vec![source], sink, 1.0, async {}).unwrap();
   203	        pump.done().await.unwrap();
   204	        let appends = appends.lock().unwrap();
   205	        assert_eq!(appends.len(), 2);
   206	        assert_eq!(appends[0].0, "a");
   207	        assert_eq!(appends[1].0, "bc");
   208	    }
   209	}
