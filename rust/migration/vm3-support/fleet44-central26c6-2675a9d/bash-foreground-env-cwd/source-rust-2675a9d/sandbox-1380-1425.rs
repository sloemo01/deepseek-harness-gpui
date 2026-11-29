# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs lines 1380-1425
  1380	    exec.agent
  1381	        .as_ref()
  1382	        .map(|agent| JobSessionId::from(agent.session().id().as_str()))
  1383	}
  1384	
  1385	fn job_error_harness(error: dsh_jobs_jobs_local::units::u039c::JobError) -> HarnessError {
  1386	    HarnessError {
  1387	        message: error.message,
  1388	        code: error.code.map(|code| code.as_str().to_owned()),
  1389	        name: Some(error.name.to_owned()),
  1390	        reason: None,
  1391	    }
  1392	}
  1393	
  1394	fn bash_job_source(
  1395	    shared: Arc<BashJobShared>,
  1396	    stream: OutputStream,
  1397	    channel: JobChannel,
  1398	) -> JobOutputSource {
  1399	    JobOutputSource::new(Some(channel), move |from_byte| {
  1400	        let read = shared
  1401	            .process
  1402	            .lock()
  1403	            .expect("bash job process poisoned")
  1404	            .as_ref()
  1405	            .map(|process| process.observed_output(stream, from_byte))
  1406	            .unwrap_or_default();
  1407	        Ok(JobSourceRead {
  1408	            text: String::from_utf8_lossy(&read.bytes).into_owned(),
  1409	            next_offset: read.next_offset,
  1410	            lossy: read.lossy,
  1411	            spill_path: None,
  1412	        })
  1413	    })
  1414	}
  1415	
  1416	fn bash_job_outcome(result: &BashRunResult) -> JobOutcome {
  1417	    let killed = result.signal.is_some() || result.aborted || result.timed_out;
  1418	    let mut detail = if killed {
  1419	        result.signal.map_or_else(
  1420	            || "killed before exit".to_owned(),
  1421	            |signal| format!("signal: {}", signal_name(signal)),
  1422	        )
  1423	    } else {
  1424	        format!("exit code: {}", result.exit_code.unwrap_or(0))
  1425	    };
