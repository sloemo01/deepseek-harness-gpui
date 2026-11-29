# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/subprocess/subprocess/src/execution.rs lines 1-100
     1	use std::collections::{BTreeMap, VecDeque};
     2	use std::ffi::OsString;
     3	use std::future::Future;
     4	use std::io;
     5	use std::path::PathBuf;
     6	use std::pin::Pin;
     7	use std::time::{Duration, Instant};
     8	use tokio::sync::{broadcast, watch};
     9	
    10	#[derive(Debug, Clone)]
    11	pub struct CancellationToken(watch::Sender<Option<Instant>>);
    12	
    13	impl Default for CancellationToken {
    14	    fn default() -> Self {
    15	        Self(watch::Sender::new(None))
    16	    }
    17	}
    18	
    19	impl CancellationToken {
    20	    pub fn cancel(&self) {
    21	        self.0.send_if_modified(|time| {
    22	            if time.is_some() {
    23	                return false;
    24	            }
    25	            *time = Some(Instant::now());
    26	            true
    27	        });
    28	    }
    29	
    30	    pub fn cancelled_at(&self) -> Option<Instant> {
    31	        *self.0.borrow()
    32	    }
    33	
    34	    pub async fn cancelled(&self) {
    35	        let mut changes = self.0.subscribe();
    36	        let _ = changes.wait_for(Option::is_some).await;
    37	    }
    38	}
    39	
    40	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
    41	pub enum StopReason {
    42	    Cancelled,
    43	    TimedOut,
    44	    Killed,
    45	}
    46	
    47	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
    48	pub enum OutputStream {
    49	    Stdout,
    50	    Stderr,
    51	}
    52	
    53	#[derive(Debug, Clone)]
    54	pub struct OutputChunk {
    55	    pub stream: OutputStream,
    56	    pub offset: u64,
    57	    pub bytes: Vec<u8>,
    58	}
    59	
    60	#[derive(Debug, Default, PartialEq, Eq)]
    61	pub struct OutputRead {
    62	    pub bytes: Vec<u8>,
    63	    pub next_offset: u64,
    64	    pub lossy: bool,
    65	}
    66	
    67	impl OutputRead {
    68	    pub fn text(&self) -> std::borrow::Cow<'_, str> {
    69	        String::from_utf8_lossy(&self.bytes)
    70	    }
    71	}
    72	
    73	pub struct OutputTail {
    74	    bytes: VecDeque<u8>,
    75	    limit: usize,
    76	    total: u64,
    77	}
    78	
    79	impl OutputTail {
    80	    pub fn new(limit: usize) -> Self {
    81	        Self {
    82	            bytes: VecDeque::new(),
    83	            limit,
    84	            total: 0,
    85	        }
    86	    }
    87	
    88	    pub fn push(&mut self, chunk: &[u8]) -> u64 {
    89	        let offset = self.total;
    90	        self.total += chunk.len() as u64;
    91	        let keep = chunk.len().min(self.limit);
    92	        let drop = self.bytes.len().saturating_sub(self.limit - keep);
    93	        self.bytes.drain(..drop);
    94	        self.bytes.extend(&chunk[chunk.len() - keep..]);
    95	        offset
    96	    }
    97	
    98	    pub fn read_from(&self, offset: u64) -> OutputRead {
    99	        let start = self.total - self.bytes.len() as u64;
   100	        let index = offset.clamp(start, self.total) - start;
