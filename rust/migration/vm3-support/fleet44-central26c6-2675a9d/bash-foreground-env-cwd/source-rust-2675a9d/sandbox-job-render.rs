# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs lines 1585-1625
  1585	        .iter()
  1586	        .filter(|chunk| chunk.channel == Some(JobChannel::Stderr))
  1587	        .map(|chunk| chunk.text.as_str())
  1588	        .collect::<String>();
  1589	    let separator = if !out.is_empty() && !out.ends_with('\n') {
  1590	        "\n"
  1591	    } else {
  1592	        ""
  1593	    };
  1594	    if err.is_empty() {
  1595	        out
  1596	    } else {
  1597	        format!("{out}{separator}[stderr]\n{err}")
  1598	    }
  1599	}
  1600	
  1601	fn render_bash_job_read(
  1602	    delta: String,
  1603	    lossy: bool,
  1604	    spill_paths: &[String],
  1605	    sandbox: Option<&dsh_shell_bash_sandbox::units::u112b::ShellSandboxInfo>,
  1606	) -> String {
  1607	    let mut notices = Vec::new();
  1608	    if lossy {
  1609	        notices.push(format!(
  1610	            "[some output was dropped from memory; full output: {}]",
  1611	            if spill_paths.is_empty() {
  1612	                "(unavailable)".to_owned()
  1613	            } else {
  1614	                spill_paths.join(", ")
  1615	            }
  1616	        ));
  1617	    }
  1618	    if let Some(sandbox) = sandbox {
  1619	        if sandbox.runner_failed {
  1620	            notices.push(format!(
  1621	                "[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]",
  1622	                sandbox.mode.as_str()
  1623	            ));
  1624	        } else if sandbox.denied {
  1625	            notices.push(sandbox_denial_marker(sandbox.mode));
