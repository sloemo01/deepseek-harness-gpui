# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs lines 1825-2075
  1825	        .and_then(Value::as_str)
  1826	        .unwrap_or_default()
  1827	        .trim()
  1828	        .is_empty()
  1829	    {
  1830	        return Err(shell_arg_error(
  1831	            "invalid description: expected a non-empty string",
  1832	        ));
  1833	    }
  1834	    if let Some(timeout) = args.get("timeoutMs").and_then(Value::as_f64)
  1835	        && (!timeout.is_finite() || timeout <= 0.0)
  1836	    {
  1837	        return Err(shell_arg_error(format!(
  1838	            "invalid timeoutMs: expected a positive number, got {}",
  1839	            args.get("timeoutMs").unwrap_or(&Value::Null)
  1840	        )));
  1841	    }
  1842	
  1843	    let run_in_background = args
  1844	        .get("run_in_background")
  1845	        .and_then(Value::as_bool)
  1846	        .unwrap_or(false);
  1847	    if run_in_background && !tool_config.enable_run_in_background {
  1848	        return Err(shell_arg_error(
  1849	            "invalid run_in_background: background execution is disabled by tool configuration",
  1850	        ));
  1851	    }
  1852	    if kind == ShellToolKind::Bash && run_in_background && jobs.is_none() {
  1853	        return Err(HarnessError {
  1854	            message: "background jobs unavailable: load @deepseek-ai/dsh-jobs and @deepseek-ai/dsh-tool-jobs".into(),
  1855	            code: Some(dsh_core_tools::units::u022b::TOOL_CONTEXT_UNAVAILABLE.into()),
  1856	            name: Some("ToolContextUnavailableError".into()),
  1857	            reason: None,
  1858	        });
  1859	    }
  1860	
  1861	    let standing = sandbox_policy
  1862	        .resolve(exec.agent.as_ref(), None)
  1863	        .map_err(|message| HarnessError::harness(message, "SANDBOX_INVALID_ROOT"))?;
  1864	    let requested_mode = args.get("sandbox_permissions").and_then(Value::as_str);
  1865	    let justification = args.get("justification").and_then(Value::as_str);
  1866	    let mut policy = standing;
  1867	    let bash_effective_mode_noop =
  1868	        kind == ShellToolKind::Bash && requested_mode == Some(policy.mode.as_str());
  1869	    if !bash_effective_mode_noop {
  1870	        validate_escalation_args(requested_mode, justification)
  1871	            .map_err(harness_from_sandbox_error)?;
  1872	    }
  1873	    if let Some(requested) = requested_mode {
  1874	        let requested_mode = SandboxMode::from_str(requested).map_err(|_| {
  1875	            harness_from_sandbox_error(dsh_sandbox_sandbox::units::u110b::SandboxEscalationError::new(
  1876	                format!(
  1877	                    "sandbox escalation to \"{requested}\" is not strictly wider than this call's current \"{}\" mode",
  1878	                    policy.mode.as_str()
  1879	                ),
  1880	                dsh_sandbox_sandbox::units::u110b::SandboxEscalationErrorCode::InvalidArgument,
  1881	            ))
  1882	        })?;
  1883	        if requested_mode != policy.mode {
  1884	            let controller = AbortController::new();
  1885	            let approval_signal = controller.signal();
  1886	            let tool_signal = exec.signal();
  1887	            let forward_tool_signal = tool_signal.clone();
  1888	            let forward = dsh_prelude::tokio::spawn(async move {
  1889	                forward_tool_signal.wait().await;
  1890	                let reason = forward_tool_signal.reason().unwrap_or_else(|| {
  1891	                    HarnessError::abort(
  1892	                        "tool call aborted",
  1893	                        dsh_core_tools::units::u022b::TOOL_ABORTED,
  1894	                    )
  1895	                });
  1896	                controller.abort(AbortReason::new(reason));
  1897	            });
  1898	            let approved = approve_escalation(
  1899	                EscalationRequest {
  1900	                    requested_mode: requested.to_owned(),
  1901	                    justification: justification.unwrap_or_default().to_owned(),
  1902	                    effective_mode: policy.mode,
  1903	                    subject: kind.subject().into(),
  1904	                },
  1905	                EscalationApproval {
  1906	                    approver: services
  1907	                        .get::<UserApprovalService>("approval")
  1908	                        .map(|service| {
  1909	                            Arc::new(ComposedEscalationApprover { service })
  1910	                                as Arc<dyn EscalationApprover<Arc<Agent>, String>>
  1911	                        }),
  1912	                    agent: exec.agent.clone(),
  1913	                    call_id: exec.call_id.clone(),
  1914	                    tool_name: kind.tool_name().into(),
  1915	                    signal: Some(approval_signal),
  1916	                },
  1917	            )
  1918	            .await;
  1919	            forward.abort();
  1920	            let approved = approved.map_err(escalation_failure_to_harness)?;
  1921	            debug_assert_eq!(approved, requested_mode);
  1922	            let mut escalated = policy;
  1923	            escalated.mode = approved;
  1924	            policy = escalated;
  1925	        }
  1926	    }
  1927	
  1928	    let session_cwd = exec
  1929	        .agent
  1930	        .as_ref()
  1931	        .and_then(|agent| agent.header().cwd.clone())
  1932	        .map(PathBuf::from)
  1933	        .unwrap_or_else(|| policy.workspace_root.clone());
  1934	    let cwd = resolve_tool_workdir(&args, &session_cwd)?;
  1935	    let facts = shell_env::ExecutionFacts {
  1936	        session_id: policy.session_id.as_deref(),
  1937	        profile: None,
  1938	        node_executable: None,
  1939	    };
  1940	    let managed_env = shell_env
  1941	        .collect(&facts)
  1942	        .map_err(|error| HarnessError::harness(error.to_string(), error.code.as_str()))?;
  1943	    let timeout = args
  1944	        .get("timeoutMs")
  1945	        .and_then(Value::as_f64)
  1946	        .map(|milliseconds| Duration::from_secs_f64(milliseconds / 1000.0));
  1947	    let cancellation = CancellationToken::default();
  1948	    let forward_cancellation = cancellation.clone();
  1949	    let signal = exec.signal();
  1950	    let forward = dsh_prelude::tokio::spawn(async move {
  1951	        signal.wait().await;
  1952	        forward_cancellation.cancel();
  1953	    });
  1954	
  1955	    let result = match (kind, shell.as_ref()) {
  1956	        (ShellToolKind::Bash, ComposedShell::Bash(executor)) => {
  1957	            if run_in_background {
  1958	                if exec.signal().aborted() {
  1959	                    forward.abort();
  1960	                    return Err(exec.signal().reason().unwrap_or_else(|| {
  1961	                        HarnessError::abort(
  1962	                            "tool call aborted",
  1963	                            dsh_core_tools::units::u022b::TOOL_ABORTED,
  1964	                        )
  1965	                    }));
  1966	                }
  1967	                let request = BashExecRequest {
  1968	                    command,
  1969	                    workdir: Some(cwd.clone()),
  1970	                    timeout,
  1971	                    on_expiry: ExpiryPolicy::None,
  1972	                    cancellation,
  1973	                    dsh_env: managed_env,
  1974	                    sandbox_policy: Some(bash_execution_policy(&policy)),
  1975	                    ..Default::default()
  1976	                };
  1977	                let spec = executor
  1978	                    .resolve(request)
  1979	                    .map_err(|error| bash_execution_error(&error))?;
  1980	                let attached = start_bash_job(
  1981	                    jobs.clone()
  1982	                        .expect("background jobs checked before dispatch"),
  1983	                    executor.clone(),
  1984	                    spec,
  1985	                    &exec,
  1986	                )
  1987	                .map_err(job_error_harness)?;
  1988	                forward.abort();
  1989	                return Ok(json!({
  1990	                    "kind":"background",
  1991	                    "jobId":attached.id.as_str(),
  1992	                    "cwd":cwd.to_string_lossy(),
  1993	                }));
  1994	            }
  1995	            let promote = tool_config.promote_on_timeout && jobs.is_some();
  1996	            if promote {
  1997	                let request = BashExecRequest {
  1998	                    command: command.clone(),
  1999	                    workdir: Some(cwd.clone()),
  2000	                    timeout,
  2001	                    on_expiry: ExpiryPolicy::None,
  2002	                    cancellation: cancellation.clone(),
  2003	                    dsh_env: managed_env.clone(),
  2004	                    sandbox_policy: Some(bash_execution_policy(&policy)),
  2005	                    ..Default::default()
  2006	                };
  2007	                let spec = executor
  2008	                    .resolve(request)
  2009	                    .map_err(|error| bash_execution_error(&error))?;
  2010	                let timeout = spec.timeout;
  2011	                let sandbox_mode = spec.sandbox_policy.mode;
  2012	                if let Ok(attached) = start_bash_job(
  2013	                    jobs.clone()
  2014	                        .expect("promotion jobs checked before dispatch"),
  2015	                    executor.clone(),
  2016	                    spec,
  2017	                    &exec,
  2018	                ) {
  2019	                    forward.abort();
  2020	                    return wait_on_bash_job(
  2021	                        jobs.clone()
  2022	                            .expect("promotion jobs checked before dispatch"),
  2023	                        attached,
  2024	                        &exec,
  2025	                        cwd,
  2026	                        timeout,
  2027	                        sandbox_mode,
  2028	                    )
  2029	                    .await;
  2030	                }
  2031	            }
  2032	            let request = BashExecRequest {
  2033	                command,
  2034	                workdir: Some(cwd.clone()),
  2035	                timeout,
  2036	                cancellation,
  2037	                dsh_env: managed_env,
  2038	                sandbox_policy: Some(bash_execution_policy(&policy)),
  2039	                ..Default::default()
  2040	            };
  2041	            let spec = executor
  2042	                .resolve(request)
  2043	                .map_err(|error| bash_execution_error(&error))?;
  2044	            let execution = executor
  2045	                .execute(spec)
  2046	                .await
  2047	                .map_err(|error| bash_execution_error(&error))?;
  2048	            let result = execution
  2049	                .result()
  2050	                .await
  2051	                .map_err(|error| bash_execution_error(&error))?;
  2052	            Ok(NormalizedShellResult::from_bash(cwd, result).to_value())
  2053	        }
  2054	        (ShellToolKind::Pwsh, ComposedShell::Pwsh(executor)) => {
  2055	            let request = dsh_shell_pwsh_sandbox::units::u109b::ShellExecRequest {
  2056	                shell: ShellRequest {
  2057	                    command,
  2058	                    cwd: Some(cwd.clone()),
  2059	                    timeout,
  2060	                    cancellation,
  2061	                    env: managed_env
  2062	                        .into_iter()
  2063	                        .map(|(key, value)| (key, Some(value)))
  2064	                        .collect(),
  2065	                    ..Default::default()
  2066	                },
  2067	                sandbox_policy: Some(pwsh_execution_policy(&policy)),
  2068	            };
  2069	            let spec = executor
  2070	                .resolve(request)
  2071	                .map_err(|error| execution_error(&error, None))?;
  2072	            let execution = executor
  2073	                .execute(spec)
  2074	                .await
  2075	                .map_err(|error| execution_error(&error, None))?;
