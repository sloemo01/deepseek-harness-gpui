# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/subprocess/subprocess-local/src/units/u104a/output.rs lines 1-280
     1	//! Bounded output tails and private spill files shared by process providers.
     2	
     3	use std::fs::{self, File, OpenOptions};
     4	use std::io::{self, Write};
     5	use std::path::PathBuf;
     6	
     7	/// Spill storage for one collected stream; `None` means tail-only collection.
     8	pub struct SpillOptions {
     9	    /// Whole-stream byte cap beyond which an incomplete spill is discarded.
    10	    pub max_bytes: u64,
    11	    /// Private directory receiving the spill file.
    12	    pub dir: PathBuf,
    13	    /// Owner-side report of a spill open or write failure, called at most once.
    14	    pub on_failure: Box<dyn Fn(&io::Error, &str) + Send + Sync>,
    15	}
    16	
    17	/// Incremental read in whole-stream byte coordinates.
    18	#[derive(Debug, Clone, PartialEq, Eq)]
    19	pub struct CollectorRead {
    20	    pub bytes: Vec<u8>,
    21	    pub next_offset: u64,
    22	    pub lossy: bool,
    23	    pub spill_path: Option<PathBuf>,
    24	}
    25	
    26	impl CollectorRead {
    27	    pub fn text(&self) -> String {
    28	        String::from_utf8_lossy(&self.bytes).into_owned()
    29	    }
    30	}
    31	
    32	/// Final collected output: tail text bytes, truncation flag, and intact spill path.
    33	#[derive(Debug, Clone, PartialEq, Eq)]
    34	pub struct CollectedOutput {
    35	    pub bytes: Vec<u8>,
    36	    pub truncated: bool,
    37	    pub spill_path: Option<PathBuf>,
    38	}
    39	
    40	impl CollectedOutput {
    41	    pub fn text(&self) -> String {
    42	        String::from_utf8_lossy(&self.bytes).into_owned()
    43	    }
    44	}
    45	
    46	/// Collects one stream with a bounded in-memory tail and optional best-effort
    47	/// complete-stream spill. Tail-keep is deliberate: errors and final results
    48	/// cluster at the end, while the spill file covers the head.
    49	pub struct OutputCollector {
    50	    max_bytes: usize,
    51	    label: String,
    52	    chunks: Vec<Vec<u8>>,
    53	    bytes: usize,
    54	    dropped: bool,
    55	    spill_file: Option<PathBuf>,
    56	    spill_writer: Option<File>,
    57	    spill_disabled: bool,
    58	    total: u64,
    59	}
    60	
    61	impl OutputCollector {
    62	    pub fn new(max_bytes: usize, label: impl Into<String>) -> Self {
    63	        Self {
    64	            max_bytes,
    65	            label: label.into(),
    66	            chunks: Vec::new(),
    67	            bytes: 0,
    68	            dropped: false,
    69	            spill_file: None,
    70	            spill_writer: None,
    71	            spill_disabled: false,
    72	            total: 0,
    73	        }
    74	    }
    75	
    76	    /// Ingest one stream chunk. On first in-memory overflow, open the spill
    77	    /// file and write all prior chunks before this one. Spill failures never
    78	    /// interrupt in-memory collection because push runs on the stream hot path.
    79	    pub fn push(&mut self, chunk: &[u8], spill: Option<&mut SpillOptions>) {
    80	        self.total = self.total.saturating_add(chunk.len() as u64);
    81	        let overflows = self.bytes + chunk.len() > self.max_bytes;
    82	        if let Some(spill) = spill
    83	            && !self.spill_disabled
    84	            && (overflows || self.spill_writer.is_some())
    85	        {
    86	            self.spill_all(spill, chunk);
    87	        }
    88	        self.chunks.push(chunk.to_vec());
    89	        self.bytes += chunk.len();
    90	        while self.bytes > self.max_bytes {
    91	            let excess = self.bytes - self.max_bytes;
    92	            let head_len = self.chunks.first().map_or(0, Vec::len);
    93	            if head_len <= excess {
    94	                if let Some(head) = self.chunks.first() {
    95	                    self.bytes -= head.len();
    96	                }
    97	                self.chunks.remove(0);
    98	            } else {
    99	                self.chunks[0].drain(..excess);
   100	                self.bytes -= excess;
   101	            }
   102	            self.dropped = true;
   103	        }
   104	    }
   105	
   106	    fn spill_all(&mut self, spill: &mut SpillOptions, chunk: &[u8]) {
   107	        if self.total > spill.max_bytes {
   108	            self.discard_spill();
   109	            return;
   110	        }
   111	        let result = (|| -> io::Result<()> {
   112	            if self.spill_writer.is_none() {
   113	                let file = spill.dir.join(format!(
   114	                    "dsh-subprocess-{}-{}-{}.log",
   115	                    std::process::id(),
   116	                    uuid::Uuid::new_v4().simple(),
   117	                    self.label
   118	                ));
   119	                let mut options = OpenOptions::new();
   120	                options.write(true).create_new(true);
   121	                #[cfg(unix)]
   122	                {
   123	                    use std::os::unix::fs::OpenOptionsExt;
   124	                    options.mode(0o600);
   125	                }
   126	                let mut writer = options.open(&file)?;
   127	                for prior in &self.chunks {
   128	                    writer.write_all(prior)?;
   129	                }
   130	                self.spill_file = Some(file);
   131	                self.spill_writer = Some(writer);
   132	            }
   133	            self.spill_writer
   134	                .as_mut()
   135	                .expect("spill writer opened")
   136	                .write_all(chunk)
   137	        })();
   138	        if let Err(error) = result {
   139	            self.discard_spill();
   140	            (spill.on_failure)(&error, &self.label);
   141	        }
   142	    }
   143	
   144	    /// Stop spilling and remove the file once it can no longer hold the complete stream.
   145	    fn discard_spill(&mut self) {
   146	        self.spill_writer = None;
   147	        if let Some(file) = self.spill_file.take() {
   148	            let _ = fs::remove_file(file);
   149	        }
   150	        self.spill_disabled = true;
   151	    }
   152	
   153	    /// Incremental read in whole-stream byte coordinates. When `from_byte` has
   154	    /// slid out of the tail window, the whole retained tail is returned with
   155	    /// `lossy`; the gap is recoverable only from the spill file.
   156	    pub fn read_from(&self, from_byte: u64) -> CollectorRead {
   157	        let window_start = self.total.saturating_sub(self.bytes as u64);
   158	        let lossy = from_byte < window_start;
   159	        let tail = self.tail_bytes();
   160	        let bytes = if lossy {
   161	            tail
   162	        } else {
   163	            let skip = from_byte
   164	                .saturating_sub(window_start)
   165	                .min(self.bytes as u64) as usize;
   166	            tail[skip..].to_vec()
   167	        };
   168	        CollectorRead {
   169	            bytes,
   170	            next_offset: self.total,
   171	            lossy,
   172	            spill_path: self.spill_file.clone(),
   173	        }
   174	    }
   175	
   176	    /// Copy the retained raw tail with the complete observed stream length.
   177	    pub fn snapshot(&self) -> (Vec<u8>, u64) {
   178	        (self.tail_bytes(), self.total)
   179	    }
   180	
   181	    /// Seal the spill writer. Rust closes through drop; after settlement reads
   182	    /// never point at a still-open file.
   183	    pub fn seal(&mut self) {
   184	        self.spill_writer = None;
   185	    }
   186	
   187	    /// Seal the spill file and return final tail output.
   188	    pub fn finalize(mut self) -> CollectedOutput {
   189	        self.seal();
   190	        CollectedOutput {
   191	            bytes: self.tail_bytes(),
   192	            truncated: self.dropped,
   193	            spill_path: self.spill_file.clone(),
   194	        }
   195	    }
   196	
   197	    fn tail_bytes(&self) -> Vec<u8> {
   198	        self.chunks.concat()
   199	    }
   200	}
   201	
   202	#[cfg(test)]
   203	mod tests {
   204	    use super::*;
   205	
   206	    fn push_plain(collector: &mut OutputCollector, chunk: &[u8]) {
   207	        collector.push(chunk, None);
   208	    }
   209	
   210	    #[test]
   211	    fn tail_is_byte_exact_across_chunk_boundaries() {
   212	        let mut collector = OutputCollector::new(4, "stdout");
   213	        push_plain(&mut collector, b"abc");
   214	        push_plain(&mut collector, b"def");
   215	        assert_eq!(collector.snapshot().0, b"cdef");
   216	        let read = collector.read_from(2);
   217	        assert_eq!(read.bytes, b"cdef");
   218	        assert!(!read.lossy);
   219	        assert_eq!(read.next_offset, 6);
   220	    }
   221	
   222	    #[test]
   223	    fn spill_starts_on_first_overflow_and_contains_prior_chunks() {
   224	        let directory =
   225	            std::env::temp_dir().join(format!("dsh-spill-test-{}", uuid::Uuid::new_v4()));
   226	        fs::create_dir(&directory).unwrap();
   227	        let failures = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
   228	        let failure_target = failures.clone();
   229	        let mut spill = SpillOptions {
   230	            max_bytes: 100,
   231	            dir: directory.clone(),
   232	            on_failure: Box::new(move |error, label| {
   233	                failure_target
   234	                    .lock()
   235	                    .unwrap()
   236	                    .push((error.to_string(), label.to_owned()));
   237	            }),
   238	        };
   239	        let mut collector = OutputCollector::new(3, "stdout");
   240	        collector.push(b"ab", Some(&mut spill));
   241	        collector.push(b"cd", Some(&mut spill));
   242	        let output = collector.finalize();
   243	        assert_eq!(output.bytes, b"bcd");
   244	        assert!(output.truncated);
   245	        let spill_path = output.spill_path.unwrap();
   246	        assert_eq!(fs::read(&spill_path).unwrap(), b"abcd");
   247	        assert!(failures.lock().unwrap().is_empty());
   248	        let _ = fs::remove_file(spill_path);
   249	        let _ = fs::remove_dir(directory);
   250	    }
   251	}
