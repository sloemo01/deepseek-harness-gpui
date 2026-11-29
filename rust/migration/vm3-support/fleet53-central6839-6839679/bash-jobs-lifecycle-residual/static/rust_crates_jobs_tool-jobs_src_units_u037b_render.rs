     1	//! Port of `render.ts`: the consuming-delta rendering, the `[status: …]`
     2	//! line, and the public job projection the tool schemas expose.
     3	
     4	use dsh_prelude::serde::{Deserialize, Serialize};
     5	
     6	use super::{JobChannel, JobChunk, JobStatus, JobView};
     7	
     8	/// Job state safe for model-authored programs; ownership and offsets are omitted.
     9	#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    10	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
    11	pub struct PublicJobSnapshot {
    12	    pub id: String,
    13	    pub kind: String,
    14	    pub label: String,
    15	    pub status: JobStatus,
    16	    /// The live progress line while running, the terminal reason once settled.
    17	    #[serde(default, skip_serializing_if = "Option::is_none")]
    18	    pub detail: Option<String>,
    19	    pub started_at: f64,
    20	    #[serde(default, skip_serializing_if = "Option::is_none")]
    21	    pub finished_at: Option<f64>,
    22	}
    23	
    24	/// The one-line qualifier the model reads beside a status: live progress
    25	/// while the job runs, the terminal reason once it settled.
    26	pub fn job_detail(progress: Option<&str>, detail: Option<&str>) -> Option<String> {
    27	    progress
    28	        .map(str::to_owned)
    29	        .or_else(|| detail.map(str::to_owned))
    30	}
    31	
    32	/// Remove ownership, offsets, and limits from a registry projection.
    33	pub fn public_job(job: &JobView) -> PublicJobSnapshot {
    34	    let detail = job_detail(job.progress.as_deref(), job.detail.as_deref());
    35	    PublicJobSnapshot {
    36	        id: job.id.clone(),
    37	        kind: job.kind.clone(),
    38	        label: job.label.clone(),
    39	        status: job.status,
    40	        detail,
    41	        started_at: job.started_at,
    42	        finished_at: job.finished_at,
    43	    }
    44	}
    45	
    46	/// Render generic status with optional detail as a bracketed status line.
    47	pub fn status_line(status: JobStatus, detail: Option<&str>) -> String {
    48	    match detail {
    49	        Some(detail) => format!("[status: {}, {}]", status.as_str(), detail),
    50	        None => format!("[status: {}]", status.as_str()),
    51	    }
    52	}
    53	
    54	/// Status line of one public snapshot.
    55	pub fn status_line_of(snapshot: &PublicJobSnapshot) -> String {
    56	    status_line(snapshot.status, snapshot.detail.as_deref())
    57	}
    58	
    59	/// Render one consuming read for the model: stdout and unlabeled chunks in
    60	/// order, then every stderr chunk in one `[stderr]` section, exactly as the
    61	/// shell tools render a foreground result. `log` chunks are producer
    62	/// narration for observers and never reach the model. Lost bytes end the
    63	/// read with the shell tools' dropped-output notice, naming the spill files
    64	/// the job's sources keep.
    65	pub fn render_model_delta(chunks: &[JobChunk], lossy: bool, spill_paths: &[String]) -> String {
    66	    let visible: Vec<&JobChunk> = chunks
    67	        .iter()
    68	        .filter(|chunk| chunk.channel != Some(JobChannel::Log))
    69	        .collect();
    70	    let out: String = visible
    71	        .iter()
    72	        .filter(|chunk| chunk.channel != Some(JobChannel::Stderr))
    73	        .map(|chunk| chunk.text.as_str())
    74	        .collect();
    75	    let err: String = visible
    76	        .iter()
    77	        .filter(|chunk| chunk.channel == Some(JobChannel::Stderr))
    78	        .map(|chunk| chunk.text.as_str())
    79	        .collect();
    80	    let separator = if !out.is_empty() && !out.ends_with('\n') {
    81	        "\n"
    82	    } else {
    83	        ""
    84	    };
    85	    let body = if !err.is_empty() {
    86	        format!("{out}{separator}[stderr]\n{err}")
    87	    } else {
    88	        out
    89	    };
    90	    if !lossy && !visible.iter().any(|chunk| chunk.gap_before) {
    91	        return body;
    92	    }
    93	    let paths = if spill_paths.is_empty() {
    94	        "(unavailable)".to_string()
    95	    } else {
    96	        spill_paths.join(", ")
    97	    };
    98	    let notice = format!("[some output was dropped from memory; full output: {paths}]");
    99	    let separator = if !body.is_empty() && !body.ends_with('\n') {
   100	        "\n"
   101	    } else {
   102	        ""
   103	    };
   104	    format!("{body}{separator}{notice}")
   105	}
