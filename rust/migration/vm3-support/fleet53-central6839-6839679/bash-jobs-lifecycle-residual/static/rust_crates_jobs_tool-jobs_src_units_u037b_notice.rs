     1	//! Port of the notice construction in `index.ts`: byte-bounded completion
     2	//! notices, inline output carriage, and result finalization helpers.
     3	
     4	use dsh_prelude::serde_json::{Value, json};
     5	
     6	use super::render::{public_job, status_line_of};
     7	use super::{JobRead, JobView};
     8	
     9	/// The durable one-line bound of every context summary (`dsh-llm`).
    10	pub const CONTEXT_SUMMARY_MAX_CHARS: usize = 120;
    11	
    12	/// Bound one notice summary to the durable one-line bound, exactly as
    13	/// `boundContextSummary` does.
    14	pub fn bound_context_summary(summary: &str) -> String {
    15	    if summary.chars().count() <= CONTEXT_SUMMARY_MAX_CHARS {
    16	        return summary.to_owned();
    17	    }
    18	    let mut out: String = summary
    19	        .chars()
    20	        .take(CONTEXT_SUMMARY_MAX_CHARS - 1)
    21	        .collect();
    22	    out.push('…');
    23	    out
    24	}
    25	
    26	fn byte_length(text: &str) -> usize {
    27	    text.len()
    28	}
    29	
    30	/// Cut `text` to at most `max_bytes` UTF-8 bytes without splitting multibyte
    31	/// characters, keeping the tail — the `TextRetainer` `tail` contract.
    32	pub fn retain_tail(text: &str, max_bytes: usize) -> String {
    33	    if byte_length(text) <= max_bytes {
    34	        return text.to_string();
    35	    }
    36	    let mut start = text.len() - max_bytes;
    37	    while start < text.len() && !text.is_char_boundary(start) {
    38	        start += 1;
    39	    }
    40	    text[start..].to_string()
    41	}
    42	
    43	/// Cut `text` to at most `max_bytes` UTF-8 bytes without splitting multibyte
    44	/// characters, keeping the head — the `TextRetainer` `head` contract.
    45	pub fn retain_head(text: &str, max_bytes: usize) -> String {
    46	    if byte_length(text) <= max_bytes {
    47	        return text.to_string();
    48	    }
    49	    let mut end = max_bytes;
    50	    while end > 0 && !text.is_char_boundary(end) {
    51	        end -= 1;
    52	    }
    53	    text[..end].to_string()
    54	}
    55	
    56	/// `fitWithSuffix`: keep `content` followed by `suffix` within `maxBytes`,
    57	/// tail-truncating the content ahead of the fixed omission marker and suffix.
    58	pub fn fit_with_suffix(
    59	    content: &str,
    60	    suffix: &str,
    61	    max_bytes: Option<usize>,
    62	    omitted: &str,
    63	) -> String {
    64	    let complete = format!("{content}{suffix}");
    65	    if max_bytes.is_none() || byte_length(&complete) <= max_bytes.unwrap() {
    66	        return complete;
    67	    }
    68	    let max_bytes = max_bytes.unwrap();
    69	    let fixed = format!(
    70	        "{}{}",
    71	        if content.ends_with(omitted.trim_start()) {
    72	            ""
    73	        } else {
    74	            omitted
    75	        },
    76	        suffix
    77	    );
    78	    let fixed_bytes = byte_length(&fixed);
    79	    if fixed_bytes >= max_bytes {
    80	        return retain_tail(&fixed, max_bytes);
    81	    }
    82	    format!("{}{}", retain_tail(content, max_bytes - fixed_bytes), fixed)
    83	}
    84	
    85	/// One-line account of a settled job for the `notice` form's collapsed row.
    86	pub fn completion_summary(job: &JobView) -> String {
    87	    bound_context_summary(&format!(
    88	        "{} {} {}",
    89	        job.kind,
    90	        job.label,
    91	        status_line_of(&public_job(job))
    92	    ))
    93	}
    94	
    95	/// The job's label as a notice names it: the first non-empty line, bounded
    96	/// like a notice summary. The model wrote the full command and holds the job id.
    97	/// Returns ` (kind: label) finished [status: …]`.
    98	pub fn notice_detail(job: &JobView) -> String {
    99	    let text = job.label.trim_start();
   100	    let label = match text.find('\n') {
   101	        None => bound_context_summary(text),
   102	        Some(newline) => bound_context_summary(&format!("{}…", &text[..newline])),
   103	    };
   104	    format!(
   105	        " ({}: {}) finished {}",
   106	        job.kind,
   107	        label,
   108	        status_line_of(&public_job(job))
   109	    )
   110	}
   111	
   112	/// The notice that carries the job's output and final result, when the
   113	/// complete text fits both `max_bytes` and the producer's cap.
   114	pub fn inline_completion_notice(job: &JobView, output: &str, max_bytes: usize) -> Option<String> {
   115	    let head = format!("background job {}{}", job.id, notice_detail(job));
   116	    let text = if output.is_empty() {
   117	        format!("{head}. No new output.")
   118	    } else {
   119	        // The TypeScript `replace(/\n$/, '')` removes exactly one trailing newline.
   120	        let trimmed = output.strip_suffix('\n').unwrap_or(output);
   121	        format!("{head}. Output:\n{trimmed}")
   122	    };
   123	    let bytes = byte_length(&text);
   124	    if bytes <= max_bytes && bytes as u64 <= job.output_limit_bytes.unwrap_or(u64::MAX) {
   125	        Some(text)
   126	    } else {
   127	        None
   128	    }
   129	}
   130	
   131	/// The completion notice that leaves the output for `job_output`, bounded to
   132	/// the producer's cap with progressively weaker fallbacks.
   133	pub fn fit_completion_notice(job: &JobView) -> String {
   134	    let prefix = format!("background job {}", job.id);
   135	    let detail = notice_detail(job);
   136	    let action = "\nDone; job_output.";
   137	    let complete = format!("{prefix}{detail}. Read its output with job_output.");
   138	    let max_bytes = match job.output_limit_bytes {
   139	        None => return complete,
   140	        Some(max_bytes) => max_bytes as usize,
   141	    };
   142	    if byte_length(&complete) <= max_bytes {
   143	        return complete;
   144	    }
   145	    let omitted = "\n[notice truncated]";
   146	    let fixed = format!("{prefix}{omitted}{action}");
   147	    let fixed_bytes = byte_length(&fixed);
   148	    if fixed_bytes <= max_bytes {
   149	        return if fixed_bytes == max_bytes {
   150	            fixed
   151	        } else {
   152	            format!(
   153	                "{}{}{}{}",
   154	                prefix,
   155	                retain_head(&detail, max_bytes - fixed_bytes),
   156	                omitted,
   157	                action
   158	            )
   159	        };
   160	    }
   161	    let compact = format!("{prefix}{action}");
   162	    if byte_length(&compact) <= max_bytes {
   163	        return compact;
   164	    }
   165	    // A partial UUID cannot identify the job. Point the model at the listing instead.
   166	    let recovery = "background job ended; use job_list for id.";
   167	    if byte_length(recovery) <= max_bytes {
   168	        return recovery.to_string();
   169	    }
   170	    retain_head("job_list", max_bytes)
   171	}
   172	
   173	/// The consuming read as the model sees it: the delta, then the result once,
   174	/// then the status line. Returns `(text, snapshot)`.
   175	pub fn read_body(read: &JobRead) -> (String, super::render::PublicJobSnapshot) {
   176	    let delta = super::render::render_model_delta(
   177	        &read.chunks,
   178	        read.lossy,
   179	        &read.job.output.spill_paths.clone().unwrap_or_default(),
   180	    );
   181	    let text = match &read.result {
   182	        None => delta,
   183	        Some(result) => {
   184	            let separator = if !delta.is_empty() && !delta.ends_with('\n') {
   185	                "\n"
   186	            } else {
   187	                ""
   188	            };
   189	            format!("{delta}{separator}{result}")
   190	        }
   191	    };
   192	    (text, public_job(&read.job))
   193	}
   194	
   195	/// Extract the text of a single-text-block content array; `None` for any
   196	/// other shape. Content blocks are JSON values at this boundary.
   197	pub fn raw_single_text(content: &[Value]) -> Option<String> {
   198	    if content.len() != 1 {
   199	        return None;
   200	    }
   201	    let block = &content[0];
   202	    if block.get("type")?.as_str()? != "text" {
   203	        return None;
   204	    }
   205	    block.get("text")?.as_str().map(str::to_owned)
   206	}
   207	
   208	/// Bound one single-text content array to `max_bytes`; any other shape is
   209	/// left for the default pipeline.
   210	pub fn bound_single_text(content: &[Value], max_bytes: usize) -> Option<Vec<Value>> {
   211	    let text = raw_single_text(content)?;
   212	    Some(vec![json!({
   213	        "type": "text",
   214	        "text": fit_with_suffix(&text, "", Some(max_bytes), "\n[result truncated]"),
   215	    })])
   216	}
   217	
   218	/// The `finalizeContent` outcome for a `job_output` result whose default
   219	/// rendering is intact: re-bounds the output/status split within the
   220	/// producer's cap.
   221	pub fn finalize_job_output_content(
   222	    value_text: &str,
   223	    value_job: &super::render::PublicJobSnapshot,
   224	    result_content: &[Value],
   225	    max_bytes: usize,
   226	) -> Option<Vec<Value>> {
   227	    let body = if value_text.is_empty() {
   228	        "(no new output)"
   229	    } else {
   230	        value_text
   231	    };
   232	    let content = body.strip_suffix('\n').unwrap_or(body);
   233	    let suffix = format!("\n{}", status_line_of(value_job));
   234	    if raw_single_text(result_content) == Some(format!("{content}{suffix}")) {
   235	        return Some(vec![json!({
   236	            "type": "text",
   237	            "text": fit_with_suffix(content, &suffix, Some(max_bytes), "\n[output truncated]"),
   238	        })]);
   239	    }
   240	    bound_single_text(result_content, max_bytes)
   241	}
