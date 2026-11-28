# Reproduction evidence at 2de7d16d3d

Static inspection of `/Users/devin/dsh-main-2de7/rust/apps/dsh-gpui/src/main.rs`.
- app uses legacy u163a browser: True (matching lines [112])
- archive request explicitly ignored: True (matching lines [973])
- local search lowercases only query: True (matching lines [2938])
- no Host search invocation in main: lines in search_workspace_sessions body calling `.search(` = []; the body instead filters `workspace_snapshot.flat` at lines 2945-2965.

## imports lines 107-114
```rust
107: use dsh_client_ui_workspace::units::u163a::model as ui_workspace_model;
108: use dsh_client_ui_workspace::units::u163a::stores::{SessionGroupBy, WorkspaceViewStore};
109: use dsh_client_ui_workspace::units::u163a::tree::{
110:     self as workspace_tree, SearchResultNode, SessionNode, UNGROUPED_KEY,
111: };
112: use dsh_client_ui_workspace::units::u163a::{
113:     WorkspaceBrowser, WorkspaceBrowserEvent, WorkspaceBrowserSnapshot,
114: };
```
## event subscription lines 960-975
```rust
960:         let workspace_events = cx.subscribe(&workspace_browser, |this, _, event, cx| {
961:             match event {
962:                 WorkspaceBrowserEvent::NewSession => this.reset_session(cx),
963:                 WorkspaceBrowserEvent::SetGroupExpanded { key, expanded } => {
964:                     this.set_workspace_group_expanded(key, *expanded, cx);
965:                 }
966:                 WorkspaceBrowserEvent::OpenSession(session) => {
967:                     this.select_workspace_session(session, cx);
968:                 }
969:                 WorkspaceBrowserEvent::SearchChanged(query) => {
970:                     this.search_workspace_sessions(query, cx);
971:                 }
972:                 WorkspaceBrowserEvent::AddWorkspace => this.add_workspace(cx),
973:                 WorkspaceBrowserEvent::ArchivedSessionRequested(_)
974:                 | WorkspaceBrowserEvent::ClearSearch => {}
975:             }
```
## local search implementation lines 2938-2968
```rust
2938:     fn search_workspace_sessions(&mut self, query: &str, cx: &mut Context<Self>) {
2939:         let query = query.trim().to_lowercase();
2940:         self.workspace_snapshot.searching = false;
2941:         self.workspace_snapshot.search.has_more = false;
2942:         if query.is_empty() {
2943:             self.workspace_snapshot.search.items.clear();
2944:         } else {
2945:             self.workspace_snapshot.search.items = self
2946:                 .workspace_snapshot
2947:                 .flat
2948:                 .iter()
2949:                 .filter(|session| {
2950:                     session.title.to_lowercase().contains(&query)
2951:                         || session.id.to_lowercase().contains(&query)
2952:                         || session
2953:                             .cwd
2954:                             .as_ref()
2955:                             .is_some_and(|cwd| cwd.to_lowercase().contains(&query))
2956:                 })
2957:                 .map(|session| SearchResultNode {
2958:                     id: session.id.clone(),
2959:                     title: session.title.clone(),
2960:                     workspace: session.cwd.clone().unwrap_or_default(),
2961:                     running: session.running,
2962:                     archived: session.archived,
2963:                     ..SearchResultNode::default()
2964:                 })
2965:                 .collect();
2966:         }
2967:         self.publish_workspace_snapshot(cx);
2968:     }
```
## add workspace implementation lines 2827-2868
```rust
2827:     fn add_workspace(&mut self, cx: &mut Context<Self>) {
2828:         if self.workspace_action_busy {
2829:             return;
2830:         }
2831:         let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
2832:             return;
2833:         };
2834:         self.workspace_action_busy = true;
2835:         let picker = self.directory_picker.clone();
2836:         cx.spawn(async move |this, cx| {
2837:             let picked = picker.pick(cx.clone()).await;
2838:             let outcome = match picked {
2839:                 Ok(Some(path)) => {
2840:                     match workspaces
2841:                         .create(workspace_api::WorkspaceCreateRequest { path })
2842:                         .await
2843:                     {
2844:                         workspace_api::RemoteResult::Ok(value) => Ok(value.workspace.workspace_id),
2845:                         workspace_api::RemoteResult::Err(error) => {
2846:                             Err(format!("{}: {}", error.code, error.message))
2847:                         }
2848:                     }
2849:                 }
2850:                 Ok(None) => Ok(String::new()),
2851:                 Err(error) => Err(error),
2852:             };
2853:             let _ = this.update(cx, |this, cx| {
2854:                 this.workspace_action_busy = false;
2855:                 match outcome {
2856:                     Ok(workspace_id) if !workspace_id.is_empty() => {
2857:                         this.start_workspace_session(workspace_id, cx);
2858:                     }
2859:                     Ok(_) => {}
2860:                     Err(error) => {
2861:                         this.workspace_error = Some(error);
2862:                     }
2863:                 }
2864:                 cx.notify();
2865:             });
2866:         })
2867:         .detach();
2868:     }
```
## workspace projection lines 431-514
```rust
431: fn project_workspace_browser(
432:     session_list: &api::SessionListState,
433:     workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
434:     view_store: &WorkspaceViewStore,
435: ) -> WorkspaceBrowserProjection {
436:     let list = ui_session_list(session_list);
437:     let mut workspaces = workspace_snapshot
438:         .map(ui_workspace_views)
439:         .unwrap_or_default();
440:     let archived = workspace_snapshot
441:         .map(|snapshot| snapshot.archived_session_ids.clone())
442:         .unwrap_or_default();
443:     let pinned = workspace_snapshot
444:         .map(|snapshot| snapshot.pinned_session_ids.clone())
445:         .unwrap_or_default();
446:     let row_state = workspace_tree::SessionRowState {
447:         pinned_session_ids: pinned,
448:         archived_session_ids: archived,
449:         archived_filter: view_store.state().archived_filter,
450:     };
451:     let statuses = ui_workspace_model::SessionStatuses::new();
452:     let current = list.main_session_id().cloned();
453:     let current_blank = current
454:         .as_ref()
455:         .filter(|id| list.by_id.get(*id).is_some_and(|summary| summary.blank));
456:     for workspace in &mut workspaces {
457:         let base = workspace_tree::order_by_recency(&workspace.session_ids, &list.by_id);
458:         let pin =
459:             current_blank.filter(|id| workspace.session_ids.iter().any(|member| member == *id));
460:         workspace.session_ids = workspace_tree::pin_current_blank(&base, pin);
461:     }
462:     let accounted: std::collections::HashSet<&str> = workspaces
463:         .iter()
464:         .flat_map(|workspace| workspace.session_ids.iter().map(String::as_str))
465:         .collect();
466:     let ungrouped_members: Vec<String> = list
467:         .ids
468:         .iter()
469:         .filter(|id| !accounted.contains(id.as_str()))
470:         .cloned()
471:         .collect();
472:     let ungrouped_base = workspace_tree::order_by_recency(&ungrouped_members, &list.by_id);
473:     let ungrouped_pin =
474:         current_blank.filter(|id| ungrouped_members.iter().any(|member| member == *id));
475:     let ungrouped_order = workspace_tree::pin_current_blank(&ungrouped_base, ungrouped_pin);
476:     let flat_members = workspace_tree::session_member_ids(&list);
477:     let flat_base = workspace_tree::order_by_recency(&flat_members, &list.by_id);
478:     let flat_pin = current_blank.filter(|id| flat_members.iter().any(|member| member == *id));
479:     let flat_order = workspace_tree::pin_current_blank(&flat_base, flat_pin);
480:     let current_group = current
481:         .as_ref()
482:         .map(|id| workspace_tree::owning_group_key(&workspaces, id));
483:     let expanded_groups = workspaces
484:         .iter()
485:         .map(|workspace| workspace.workspace_id.clone())
486:         .chain(std::iter::once(UNGROUPED_KEY.to_owned()))
487:         .filter(|key| {
488:             view_store
489:                 .state()
490:                 .group_expansion
491:                 .get(key)
492:                 .copied()
493:                 .unwrap_or_else(|| current_group.as_ref() == Some(key))
494:         })
495:         .collect();
496:     let groups = workspace_tree::derive_groups(
497:         &list,
498:         &workspaces,
499:         &row_state,
500:         &statuses,
501:         &workspace_tree::TreeView {
502:             expanded_groups,
503:             ungrouped_order: Some(ungrouped_order),
504:         },
505:     );
506:     let flat = workspace_tree::derive_flat(&list, &flat_order, &row_state, &statuses);
507:     let empty = groups.is_empty() && flat.is_empty();
508:     WorkspaceBrowserProjection {
509:         groups,
510:         flat,
511:         empty,
512:         workspaces,
513:     }
514: }
```

`u165c` reference count in main.rs: 0
