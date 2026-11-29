   259	    pub fn register(
   260	        &self,
   261	        name: String,
   262	        variables: BTreeMap<String, String>,
   263	        resolver: Arc<dyn Contributor>,
   264	    ) -> Result<Registration, RegistrationError> {
   265	        let invalid = RegistrationError::new;
   266	        let mut contributions = self
   267	            .contributors
   268	            .lock()
   269	            .expect("shell environment registry");
   270	        if name.trim().is_empty() {
   271	            return Err(invalid(
   272	                "bash env contributor name must be non-empty".into(),
   273	            ));
   274	        }
   275	        if contributions.contains_key(&name) {
   276	            return Err(invalid(format!(
   277	                "bash env contributor \"{name}\" is already registered"
   278	            )));
   279	        }
   280	        for (key, description) in &variables {
   281	            if !valid_key(key) {
   282	                return Err(invalid(format!(
   283	                    "bash env contributor \"{name}\" declared invalid key \"{key}\""
   284	                )));
   285	            }
   286	            if RESERVED.contains(&key.as_str()) {
   287	                return Err(invalid(format!(
   288	                    "bash env contributor \"{name}\" cannot own reserved key \"{key}\""
   289	                )));
   290	            }
   291	            if description.trim().is_empty() {
   292	                return Err(invalid(format!(
   293	                    "bash env contributor \"{name}\" must describe \"{key}\""
   294	                )));
   295	            }
   296	            if let Some((owner, _)) = contributions
   297	                .iter()
   298	                .find(|(_, contribution)| contribution.variables.contains_key(key))
   299	            {
   300	                return Err(invalid(format!(
   301	                    "bash env key \"{key}\" is already owned by contributor \"{owner}\"; contributor \"{name}\" cannot also own it"
   302	                )));
   303	            }
   304	        }
   305	        contributions.insert(
   306	            name.clone(),
   307	            Arc::new(Contribution {
   308	                variables,
   309	                resolver,
   310	            }),
   311	        );
   312	        Ok(Registration {
   313	            registry: Arc::downgrade(&self.contributors),
   314	            name,
   315	        })
   316	    }
   317	
   318	    /// Register one complete contributor, mirroring the object-shaped oracle API.
   319	    pub fn register_contributor(
   320	        &self,
   321	        contributor: BashEnvContributor,
   322	    ) -> Result<Registration, RegistrationError> {
   323	        self.register(
   324	            contributor.name,
   325	            contributor
   326	                .variables
   327	                .into_iter()
   328	                .map(|(key, variable)| (key, variable.description))
   329	                .collect(),
   330	            contributor.resolver,
   331	        )
   332	    }
   333	
   334	    pub fn collect(&self, facts: &ExecutionFacts<'_>) -> Result<ManagedEnvironment, ShellEnvError> {
   335	        let contributions = self
   336	            .contributors
   337	            .lock()
   338	            .expect("shell environment registry")
   339	            .clone();
   340	        let mut values = ManagedEnvironment::from([
   341	            (DSH_HOME_ENV.into(), self.home.as_os_str().into()),
   342	            (DSH_SHELL_KEY.into(), "1".into()),
   343	        ]);
   344	        if let Some(session_id) = facts.session_id {
   345	            values.insert(DSH_SESSION_ID_KEY.into(), session_id.into());
   346	        }
   347	        if let Some(profile) = &facts.profile {
   348	            values.insert(DSH_PROFILE_KEY.into(), profile.name.into());
   349	            values.insert(
   350	                DSH_PROFILE_DIR_KEY.into(),
   351	                profile.directory.as_os_str().into(),
   352	            );
   353	            let install_dir = profile
   354	                .install_anchor
   355	                .parent()
   356	                .filter(|path| !path.as_os_str().is_empty())
   357	                .unwrap_or(Path::new("."));
   358	            values.insert(DSH_INSTALL_DIR_KEY.into(), install_dir.as_os_str().into());
   359	        }
   360	        if let Some(node) = facts.node_executable {
   361	            values.insert(DSH_NODE_EXECUTABLE_KEY.into(), node.as_os_str().into());
   362	        }
   363	        for (name, contribution) in contributions {
   364	            for (key, value) in contribution.resolver.resolve(facts) {
   365	                if !contribution.variables.contains_key(&key) {
   366	                    return Err(ShellEnvError::new(
   367	                        format!(
   368	                            "bash env contributor \"{name}\" returned undeclared key \"{key}\""
   369	                        ),
   370	                        ShellEnvErrorCode::ContributionInvalid,
   371	                    ));
   372	                }
   373	                values.insert(OsString::from(key), value.into());
   374	            }
   375	        }
   376	        Ok(values)
   377	    }
   378	
   379	    pub fn list(&self) -> Vec<Variable> {
   380	        let contributions = self
   381	            .contributors
   382	            .lock()
   383	            .expect("shell environment registry");
   384	        let mut values: Vec<_> = contributions
   385	            .iter()
   386	            .flat_map(|(name, contribution)| {
   387	                contribution
   388	                    .variables
   389	                    .iter()
   390	                    .map(move |(key, description)| Variable {
   391	                        key: key.clone(),
   392	                        contributor: name.clone(),
   393	                        description: description.clone(),
   394	                    })
   395	            })
   396	            .collect();
   397	        values.sort_by(|left, right| compare_env_keys(&left.key, &right.key));
   398	        values
   399	    }
   400	}
   401	
   402	/// Load the shell-env plugin core with process ambient home settings.
   403	///
   404	/// Cordis service installation is an integration hook outside this unit; this
   405	/// function performs the oracle `apply` behavior that is platform-neutral:
   406	/// resolve the configured/ambient/default home and construct the registry.
   407	pub fn apply(config: Config) -> ShellEnvironment {
   408	    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
   409	    let home = std::env::var_os("HOME")
   410	        .map(PathBuf::from)
   411	        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
   412	        .unwrap_or_else(|| PathBuf::from("~"));
   413	    let environment = std::env::var(DSH_HOME_ENV).ok();
   414	    ShellEnvironment::new(resolve_home(
   415	        config.dsh_home.as_deref().map(Path::new),
   416	        environment.as_deref(),
   417	        &home,
   418	        &cwd,
   419	    ))
   420	}
   421	
   422	fn valid_key(key: &str) -> bool {
   423	    let Some(suffix) = key.strip_prefix(DSH_ENV_PREFIX) else {
   424	        return false;
   425	    };
   426	    let mut bytes = suffix.bytes();
   427	    bytes.next().is_some_and(|byte| byte.is_ascii_uppercase())
   428	        && bytes.all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
   429	}
   430	
