//! The methods a phone can call.
use super::*;
use crate::{
    config, git,
    host::Methods,
    paths::{metadata, occurrence, read_folder},
    search::search,
    turns::{page, seconds},
};

fn term(params: &Value) -> Result<&str, Fault> {
    let term = params["searchTerm"].as_str().unwrap_or("").trim();
    if term.is_empty() { Err(Fault::invalid("searchTerm is required")) } else { Ok(term) }
}
fn path(params: &Value) -> &str {
    params["path"].as_str().unwrap_or("")
}
fn roots(params: &Value) -> Vec<String> {
    params["roots"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}
const CONTEXT: usize = 60;

impl Bridge {
    /// Read-only git inside a conversation's folder, for the phone's changes
    /// view. Nothing else runs: a command from a phone would pass by DSH's
    /// sandbox and approvals.
    async fn exec(&self, params: &Value, phone: &Phone) -> Result<Value, Fault> {
        if let Some(home) = git::home_answer(&params["command"], &self.home) {
            return Ok(home);
        }
        let folders = self.folders().await;
        if git::probe(&params["command"]).is_none() {
            return git::git(params, &folders).await;
        }
        let (answer, output) = git::answer(params, &folders).await?;
        if let Some(output) = output {
            phone.notify("command/exec/outputDelta", output);
        }
        Ok(answer)
    }
    async fn files(&self, roots: Vec<String>, query: &Value) -> Value {
        let (query, folders) = (query.as_str().unwrap_or("").to_owned(), self.folders().await);
        let found = tokio::task::spawn_blocking(move || search(&roots, &query, &folders)).await;
        json!(found.unwrap_or_default())
    }
    async fn typed_search(&self, params: &Value) -> Value {
        let id = params["sessionId"].as_str().unwrap_or("");
        let held = self.state().searches.get(id).cloned();
        if let Some((roots, phone)) = held {
            let files = self.files(roots, &params["query"]).await;
            let query = params["query"].as_str().unwrap_or("");
            phone.notify("fuzzyFileSearch/sessionUpdated", json!({ "sessionId": id, "query": query, "files": files }));
            phone.notify("fuzzyFileSearch/sessionCompleted", json!({ "sessionId": id }));
        }
        json!({})
    }
    async fn found(&self, params: &Value) -> Result<(Vec<Value>, HashMap<String, Value>), Fault> {
        let (mut threads, snippets) = self.listed(params).await?;
        let term = params["searchTerm"].as_str().unwrap_or("").trim().to_lowercase();
        let text = |thread: &Value, key: &str| thread[key].as_str().unwrap_or("").to_lowercase();
        threads.retain(|thread| {
            term.is_empty()
                || snippets.contains_key(thread["id"].as_str().unwrap_or(""))
                || format!("{} {}", text(thread, "name"), text(thread, "preview")).contains(&term)
        });
        Ok((threads, snippets))
    }
    /// The places in one conversation a word is found, so the phone can go to
    /// the message.
    async fn occurrences(&self, params: &Value, stop: &CancellationToken) -> Result<Value, Fault> {
        let term = term(params)?;
        let (_, thread) = self.open_thread(thread_id(params)?, None, stop).await?;
        let turns = thread["turns"].as_array().map_or(&[][..], Vec::as_slice);
        let mut found = vec![];
        for (at, turn) in turns.iter().enumerate() {
            for item in turn["items"].as_array().into_iter().flatten() {
                let text = match item["type"].as_str() {
                    Some("userMessage") => {
                        let parts = item["content"].as_array().into_iter().flatten();
                        parts.map(|part| part["text"].as_str().unwrap_or("")).collect::<Vec<_>>().join("\n")
                    }
                    Some("agentMessage") => item["text"].as_str().unwrap_or("").into(),
                    _ => continue,
                };
                if let Some(hit) = occurrence(&text, term, CONTEXT) {
                    let place = json!({ "turnId": turn["id"], "itemId": item["id"], "turnCursor": (turns.len() - 1 - at).to_string() });
                    found.push(with(place, hit));
                }
            }
        }
        let page = page(found, params);
        Ok(json!({ "data": page["data"], "nextCursor": page["nextCursor"] }))
    }
    async fn skills(&self, params: &Value) -> Value {
        let asked = params["cwds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned);
        let mut folders: Vec<String> = asked.collect();
        if folders.is_empty() {
            let first = self.dsh.workspaces().first().and_then(|entry| entry["path"].as_str().map(str::to_owned));
            folders.push(first.unwrap_or_default());
        }
        let lists = folders.iter().map(async |cwd| {
            let skills = self.dsh.skills(cwd).await.into_iter().map(|skill| {
                let path = if skill["path"].is_null() { &skill["name"] } else { &skill["path"] };
                json!({
                    "name": skill["name"], "description": skill["description"].as_str().unwrap_or(""), "shortDescription": null,
                    "interface": null, "dependencies": null, "path": path, "scope": "user", "enabled": true, "pluginId": null,
                })
            });
            json!({ "cwd": cwd, "errors": [], "skills": skills.collect::<Vec<_>>() })
        });
        json!({ "data": futures::future::join_all(lists).await })
    }
    /// The figures of the account's own usage page.
    async fn usage(&self) -> Value {
        let profile = self.dsh.profile().await.filter(|profile| profile["available"] != false).unwrap_or(Value::Null);
        let days = profile["days"].as_array().map(|days| {
            days.iter().map(|day| json!({ "startDate": day["date"], "tokens": day["tokens"] })).collect::<Vec<_>>()
        });
        json!({
            "summary": {
                "lifetimeTokens": profile["lifetimeTokens"], "peakDailyTokens": profile["peakDailyTokens"],
                "longestRunningTurnSec": profile["longestRunningTurnSeconds"],
                "currentStreakDays": profile["currentStreakDays"], "longestStreakDays": profile["longestStreakDays"],
            },
            "dailyUsageBuckets": days,
        })
    }
    async fn archive(&self, params: &Value, stop: &CancellationToken, archive: bool) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        if !archive {
            self.dsh.call("workspace/unarchiveSession", json!({ "sessionId": id })).await?;
            return Ok(json!({ "thread": self.open_thread(id, None, stop).await?.1 }));
        }
        let request = json!({ "sessionId": id, "stopActivity": true });
        self.dsh.call("workspace/archiveSession", request).await.map_err(|_| Fault::no_thread(id))?;
        self.state().running.remove(id);
        Ok(json!({}))
    }
    async fn rename(&self, params: &Value) -> Result<Value, Fault> {
        let (id, name) = (thread_id(params)?, params["name"].as_str().unwrap_or(""));
        self.dsh.call("session/rename", json!({ "sessionId": id, "title": name })).await?;
        self.state().emit(id, "thread/name/updated", json!({ "threadId": id, "threadName": name }));
        Ok(json!({}))
    }
    async fn change_settings(&self, params: &Value) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        self.dsh.open(id).await?;
        let conversation = self.dsh.read(id).await?;
        self.catalog.apply(id, conversation.model.as_ref(), params).await?;
        self.apply_permission(id, params);
        self.apply_speed(id, params).await?;
        Ok(json!({}))
    }
}

#[async_trait]
impl Methods for Bridge {
    async fn call(&self, method: &str, params: &Value, phone: &Phone, stop: &CancellationToken) -> Option<Result<Value, Fault>> {
        let empty = || Ok(json!({ "data": [], "nextCursor": null }));
        let client = phone.client();
        Some(match method {
            "initialize" => {
                let (os, windows) = (std::env::consts::OS, cfg!(windows));
                let family = if windows { "windows" } else { "unix" };
                Ok(json!({ "codexHome": "", "platformFamily": family, "platformOs": os, "userAgent": self.user_agent }))
            }
            "account/read" => {
                let plan = self.dsh.quota().await.and_then(|quota| quota["planType"].as_str().map(str::to_owned));
                let account = json!({ "type": "chatgpt", "email": null, "planType": plan.as_deref().unwrap_or("unknown") });
                Ok(json!({ "account": account, "requiresOpenaiAuth": false }))
            }
            "account/rateLimits/read" => Ok(self.limits().await),
            "account/usage/read" => Ok(self.usage().await),
            "modelProvider/capabilities/read" => {
                Ok(json!({ "imageGeneration": false, "namespaceTools": false, "webSearch": false }))
            }
            "model/list" => self.catalog.list().await,
            "configRequirements/read" => Ok(json!({ "requirements": {
                "allowedSandboxModes": ["workspace-write", "danger-full-access"],
                "allowedApprovalPolicies": ["on-request", "never"], "allowRemoteControl": true,
            } })),
            "config/read" => Ok(json!({ "config": self.config.read(), "origins": {}, "layers": null })),
            "config/batchWrite" => {
                self.config.write(&params["edits"]);
                Ok(json!({ "status": "ok", "version": "1", "filePath": "/dsh/config.toml", "overriddenMetadata": null }))
            }
            "command/exec" => self.exec(params, phone).await,
            "plugin/installed" => Ok(json!({ "marketplaceLoadErrors": [], "marketplaces": [] })),
            // The phone prepares a folder before a new chat; chats here use
            // DSH's own folders, so none is made.
            "fs/createDirectory" | "thread/readState/update" => Ok(json!({})),
            "fs/writeFile" => self.uploads.write(client, params).map(|()| json!({})),
            "fs/readFile" => self.uploads.read(client, &params["path"]),
            "fs/getMetadata" => {
                let known = self.uploads.metadata(client, &params["path"]).or_else(|| metadata(path(params)));
                let now = chrono::Utc::now().timestamp_millis();
                Ok(known.unwrap_or_else(|| {
                    json!({ "isDirectory": true, "isFile": false, "isSymlink": false, "createdAtMs": now, "modifiedAtMs": now })
                }))
            }
            "fs/readDirectory" => Ok(json!({ "entries": read_folder(path(params)) })),
            "collaborationMode/list" => Ok(json!({ "data": [] })),
            "thread/attachment/list" | "permissionProfile/list" | "threadSection/list" | "experimentalFeature/list" => empty(),
            "thread/goal/get" => Ok(json!({ "goal": null })),
            "currentTime/read" => Ok(json!({ "currentTimeAt": seconds(None) })),
            "thread/realtime/listVoices" => Ok(json!({ "voices": config::voices() })),
            "thread/realtime/start" => Ok(self.join_voice(params, phone)),
            "thread/realtime/stop" | "thread/realtime/appendText" | "thread/realtime/appendSpeech" => {
                if let (Some(voice), Some(id)) = (&self.voice, params["threadId"].as_str()) {
                    match (method, params["text"].as_str()) {
                        ("thread/realtime/stop", _) => drop(voice.stop(id)),
                        (_, Some(text)) => voice.add_text(id, text, method == "thread/realtime/appendSpeech"),
                        _ => {}
                    }
                }
                Ok(json!({}))
            }
            "thread/loaded/list" => {
                Ok(json!({ "data": self.state().watching.keys().collect::<Vec<_>>(), "nextCursor": null }))
            }
            "thread/unsubscribe" => Ok(json!({ "status": "notSubscribed" })),
            "thread/settings/update" => self.change_settings(params).await,
            "thread/list" => self.found(params).await.map(|(threads, _)| page(threads, params)),
            "thread/search" => match term(params) {
                Err(error) => Err(error),
                Ok(_) => self.found(params).await.map(|(threads, snippets)| {
                    let hits = threads.into_iter().map(|thread| {
                        let passage = snippets.get(thread["id"].as_str().unwrap_or("")).filter(|text| !text.is_null());
                        let passage = passage.or(Some(&thread["name"])).filter(|text| !text.is_null());
                        json!({ "snippet": passage.unwrap_or(&thread["preview"]), "thread": thread })
                    });
                    page(hits.collect(), params)
                }),
            },
            "thread/searchOccurrences" => self.occurrences(params, stop).await,
            "project/list" => {
                let list = self.dsh.workspaces();
                Ok(page(list.iter().enumerate().map(|(at, entry)| config::project(entry, at)).collect(), params))
            }
            "project/read" => {
                let list = self.dsh.workspaces();
                let wanted = params["projectId"].as_str().unwrap_or("");
                let found = list.iter().position(|entry| entry["id"] == wanted);
                let missing = || Fault::invalid(format!("Project not found: {}", crate::rpc::clip(wanted, 80)));
                found.map(|at| json!({ "project": config::project(&list[at], at) })).ok_or_else(missing)
            }
            "thread/turns/list" => self.list_turns(params, phone, stop).await,
            "thread/items/list" => self.list_items(params, phone, stop).await,
            "thread/read" if params["includeTurns"] == false => match thread_id(params) {
                Err(error) => Err(error),
                Ok(id) => self.metadata(id).await.map(|thread| {
                    json!({ "thread": with(thread, json!({ "historyMode": "paginated" })) })
                }),
            },
            "thread/read" => match thread_id(params) {
                Err(error) => Err(error),
                Ok(id) => self.open_thread(id, None, stop).await.map(|(_, thread)| json!({ "thread": thread })),
            },
            "thread/resume" => self.resume(params, phone, stop).await,
            "thread/start" if params["ephemeral"] == true => Ok(self.title_thread()),
            "thread/start" => self.create(params, phone, stop).await,
            "thread/fork" => self.fork(params, phone, stop).await,
            "thread/archive" => self.archive(params, stop, true).await,
            "thread/unarchive" => self.archive(params, stop, false).await,
            "thread/name/set" => self.rename(params).await,
            "thread/compact/start" => self.compact(params, phone).await,
            "fuzzyFileSearch" => Ok(json!({ "files": self.files(roots(params), &params["query"]).await })),
            "fuzzyFileSearch/sessionStart" => {
                let id = params["sessionId"].as_str().unwrap_or("").to_owned();
                self.state().searches.insert(id, (roots(params), phone.clone()));
                Ok(json!({}))
            }
            "fuzzyFileSearch/sessionUpdate" => Ok(self.typed_search(params).await),
            "fuzzyFileSearch/sessionStop" => {
                self.state().searches.remove(params["sessionId"].as_str().unwrap_or(""));
                Ok(json!({}))
            }
            "skills/list" => Ok(self.skills(params).await),
            "turn/start" => {
                let titled = params["threadId"].as_str().is_some_and(|id| self.state().titles.contains_key(id));
                if titled { Ok(self.title_turn(params, phone)) } else { self.start_turn(params, Some(phone), None).await }
            }
            "turn/interrupt" => self.interrupt(params).await,
            "turn/steer" => self.steer(params, phone).await,
            "thread/queue/list" => {
                let state = self.state();
                let queue = params["threadId"].as_str().and_then(|id| state.queues.get(id));
                Ok(json!({ "data": queue.map_or(&[][..], Vec::as_slice), "nextCursor": null }))
            }
            "thread/queue/add" => self.queue(params, phone).await,
            "thread/queue/delete" => self.unqueue(params),
            "thread/queue/reorder" => self.reorder(params),
            "thread/queue/start" => match thread_id(params) {
                Err(error) => Err(error),
                Ok(id) => self.start_queued(id, Some(phone), params["queuedSubmissionId"].as_str(), &Value::Null).await,
            },
            _ => return None,
        })
    }
    fn opened(&self, phone: &Phone) {
        self.adopt(phone);
    }
    fn closed(&self, phone: &Phone) {
        self.forget(phone);
    }
}
