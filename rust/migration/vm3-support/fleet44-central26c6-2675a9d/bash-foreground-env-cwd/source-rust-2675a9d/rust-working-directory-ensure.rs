   360	            })
   361	        })
   362	        .await
   363	    }
   364	
   365	    /// Terminal validation of `ensure` inside the access waterfall.
   366	    async fn ensure_validated(
   367	        &self,
   368	        agent: Arc<dyn AgentFacade>,
   369	        control: CancellationToken,
   370	    ) -> Result<String, HarnessError> {
   371	        let session = agent.session();
   372	        let current = self.get(&session);
   373	        let target = self.fs.resolve(&current, None, &control).await?;
   374	        let info = self.fs.stat(&target, &control).await?;
   375	        control.check()?;
   376	        agent.assert_active()?;
   377	        if info.map(|i| i.file_type) == Some(FsFileType::Directory) {
   378	            if self.projection_state(&session).is_none() {
   379	                session.append("workspace-root/change", json!({ "cwd": current }))?;
   380	            }
   381	            return Ok(current);
   382	        }
   383	        let original = session
   384	            .header_cwd()
   385	            .unwrap_or_else(|| self.default_directory.clone());
   386	        let unavailable_message = format!(
   387	            "working-directory: directory does not exist: {}; the current working directory {} is also unavailable",
   388	            js(&original),
   389	            js(&current),
   390	        );
   391	        let restored = self
   392	            .directory(&original, &original, &control, move || {
   393	                WorkingDirectoryError::new(
   394	                    unavailable_message,
   395	                    WorkingDirectoryErrorCode::Unavailable,
   396	                )
   397	            })
   398	            .await?;
   399	        self.commit(&agent, &restored, true, &control)?;
   400	        Ok(restored)
   401	    }
   402	
   403	    /// Terminal validation of `set` inside the access waterfall.
   404	    async fn set_validated(
   405	        &self,
   406	        agent: Arc<dyn AgentFacade>,
   407	        path: String,
   408	        control: CancellationToken,
   409	    ) -> Result<String, HarnessError> {
   410	        if path.is_empty() {
   411	            return Err(WorkingDirectoryError::new(
   412	                "working-directory: path must not be empty",
   413	                WorkingDirectoryErrorCode::Invalid,
   414	            ));
   415	        }
   416	        let cwd = self.get(&agent.session());
   417	        let missing_message = format!("working-directory: directory does not exist: {}", js(&path));
   418	        let directory = self
   419	            .directory(&path, &cwd, &control, move || {
   420	                WorkingDirectoryError::new(missing_message, WorkingDirectoryErrorCode::NotFound)
   421	            })
   422	            .await?;
   423	        self.commit(&agent, &directory, false, &control)?;
   424	        Ok(directory)
   425	    }
   426	
   427	    /// Resolve, stat, and canonicalize one candidate directory. `missing`
   428	    /// builds the failure when the target is absent or not a directory.
   429	    async fn directory(
   430	        &self,
   431	        path: &str,
   432	        cwd: &str,
   433	        control: &CancellationToken,
   434	        missing: impl FnOnce() -> HarnessError,
   435	    ) -> Result<String, HarnessError> {
   436	        let target = self.fs.resolve(path, Some(cwd), control).await?;
   437	        let info = self.fs.stat(&target, control).await?;
   438	        control.check()?;
   439	        if info.map(|i| i.file_type) != Some(FsFileType::Directory) {
   440	            return Err(missing());
   441	        }
   442	        Ok(self.fs.process_path(&target))
   443	    }
   444	
   445	    /// Commit a validated directory change: durable event first, then the
   446	    /// model-visible transition notice. A notice failure is warned without
   447	    /// reverting the committed state.
   448	    fn commit(
   449	        &self,
   450	        agent: &Arc<dyn AgentFacade>,
   451	        directory: &str,
   452	        recovered: bool,
   453	        control: &CancellationToken,
   454	    ) -> Result<(), HarnessError> {
   455	        control.check()?;
   456	        agent.assert_active()?;
   457	        let session = agent.session();
   458	        let previous = self.get(&session);
   459	        if previous == directory {
   460	            return Ok(());
   461	        }
   462	        session.append("workspace-root/change", json!({ "cwd": directory }))?;
   463	        let text = if recovered {
   464	            format!(
   465	                "The working directory {} is unavailable. The working directory is now {}.",
   466	                js(&previous),
   467	                js(directory),
   468	            )
   469	        } else {
   470	            format!(
   471	                "The working directory changed from {} to {}.",
   472	                js(&previous),
   473	                js(directory),
   474	            )
   475	        };
   476	        if let Err(error) = agent.inject_user_message(&text, WORKING_DIRECTORY_SOURCE_KIND) {
   477	            (self.warn)(&format!(
   478	                "working-directory: committed {}, but could not queue its notice: {}",
   479	                js(directory),
   480	                error.js_string(),
   481	            ));
   482	        }
   483	        Ok(())
   484	    }
   485	
   486	    /// Run the `working-directory/access` waterfall: listeners in registration
   487	    /// order delegate through `next`; the innermost step validates and commits.
   488	    async fn access_waterfall(
   489	        &self,
   490	        agent: Arc<dyn AgentFacade>,
   491	        path: Option<String>,
   492	        control: CancellationToken,
   493	        terminal: impl FnOnce() -> BoxFuture<'static, Result<String, HarnessError>> + Send + 'static,
   494	    ) -> Result<String, HarnessError> {
   495	        let listeners = self
   496	            .access_listeners
   497	            .read()
   498	            .expect("access listeners poisoned")
   499	            .1
   500	            .clone();
   501	        let chain = AccessChain {
   502	            listeners,
   503	            index: 0,
   504	            request: AccessRequest {
   505	                agent,
   506	                path,
   507	                signal: control,
   508	            },
   509	            terminal: Some(Box::new(terminal)),
   510	        };
   511	        chain.next().await
   512	    }
   513	
   514	    /// Serialize one operation per Session, combining the caller's
   515	    /// cancellation with the service lifecycle. Mirrors the oracle exactly:
   516	    /// operations chain behind the previous one for the same Session even when
   517	    /// it failed; the abort check and fiber check run after the chain
   518	    /// position is acquired, so an operation cancelled while queued fails fast
   519	    /// and the next queued change still proceeds; every operation is tracked
   520	    /// for disposal drain.
