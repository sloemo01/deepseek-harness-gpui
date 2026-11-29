# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs lines 1180-1290
  1180	        *self
  1181	            .stderr_offset
  1182	            .lock()
  1183	            .expect("shell execution stderr cursor poisoned") = err.next_offset;
  1184	        let stdout = String::from_utf8_lossy(&out.bytes).into_owned();
  1185	        let stderr = String::from_utf8_lossy(&err.bytes).into_owned();
  1186	        let separator = if !stdout.is_empty() && !stdout.ends_with('\n') {
  1187	            "\n"
  1188	        } else {
  1189	            ""
  1190	        };
  1191	        let delta = if stderr.is_empty() {
  1192	            stdout
  1193	        } else {
  1194	            format!("{stdout}{separator}[stderr]\n{stderr}")
  1195	        };
  1196	        ShellProcessRead {
  1197	            delta,
  1198	            lossy: out.lossy || err.lossy,
  1199	        }
  1200	    }
  1201	
  1202	    /// Settle the process and project the foreground result. Nonzero exits,
  1203	    /// timeout kills, and caller aborts are results; infrastructure failures
  1204	    /// and proven runner failures are errors.
  1205	    pub async fn result(self) -> Result<BashRunResult, BashSandboxError> {
  1206	        if self.preparation_timed_out {
  1207	            return Ok(BashRunResult {
  1208	                exit_code: None,
  1209	                signal: None,
  1210	                timed_out: true,
  1211	                aborted: false,
  1212	                timeout: self.timeout,
  1213	                stdout: CollectedOutput::default(),
  1214	                stderr: CollectedOutput::default(),
  1215	                sandbox: Some(ShellSandboxInfo {
  1216	                    mode: self.mode,
  1217	                    denied: false,
  1218	                    enforcement: None,
  1219	                    runner_failed: false,
  1220	                }),
  1221	            });
  1222	        }
  1223	        if let Some(error) = self
  1224	            .spawn_error
  1225	            .lock()
  1226	            .expect("shell execution spawn error poisoned")
  1227	            .take()
  1228	        {
  1229	            if self.cancellation.cancelled_at().is_some() {
  1230	                return Err(BashSandboxError::Cancelled);
  1231	            }
  1232	            if let Some(facts) = &self.facts
  1233	                && is_runner_spawn_failure(&error, Some(&facts.runner_program), &facts.workdir)
  1234	            {
  1235	                return Err(BashSandboxError::SandboxUnavailable(
  1236	                    SandboxUnavailableError::new(
  1237	                        facts.mode,
  1238	                        Some(node_runner_spawn_detail(&error, &facts.runner_program)),
  1239	                    ),
  1240	                ));
  1241	            }
  1242	            return Err(BashSandboxError::Io(error));
  1243	        }
  1244	        let process = self
  1245	            .process
  1246	            .lock()
  1247	            .expect("shell execution process poisoned")
  1248	            .take()
  1249	            .ok_or_else(|| BashSandboxError::InvalidInput("execution already settled".into()))?;
  1250	        let outcome = match process.wait().await {
  1251	            Ok(outcome) => outcome,
  1252	            Err(error) => return Err(BashSandboxError::from(error)),
  1253	        };
  1254	        *self
  1255	            .final_output
  1256	            .lock()
  1257	            .expect("shell execution final output poisoned") = FinalProcessOutput {
  1258	            stdout: Some(clone_output_read(&outcome.stdout)),
  1259	            stderr: Some(clone_output_read(&outcome.stderr)),
  1260	        };
  1261	        let timed_out = outcome.stopped == Some(StopReason::TimedOut);
  1262	        let aborted = !timed_out
  1263	            && (outcome.stopped == Some(StopReason::Cancelled)
  1264	                || self.cancellation.cancelled_at().is_some());
  1265	        let sandbox = self.sandbox();
  1266	        Ok(BashRunResult {
  1267	            exit_code: outcome.exit_code,
  1268	            signal: outcome.signal,
  1269	            timed_out,
  1270	            aborted,
  1271	            timeout: self.timeout,
  1272	            stdout: collected(outcome.stdout),
  1273	            stderr: collected(outcome.stderr),
  1274	            sandbox: sandbox.or_else(|| {
  1275	                if self.mode == SandboxMode::DangerFullAccess {
  1276	                    Some(ShellSandboxInfo {
  1277	                        mode: self.mode,
  1278	                        denied: false,
  1279	                        enforcement: None,
  1280	                        runner_failed: false,
  1281	                    })
  1282	                } else {
  1283	                    self.facts.as_ref().map(|facts| ShellSandboxInfo {
  1284	                        mode: facts.mode,
  1285	                        denied: false,
  1286	                        enforcement: Some(facts.enforcement),
  1287	                        runner_failed: false,
  1288	                    })
  1289	                }
  1290	            }),
