//! Edits of a running row that its plugin takes without a remount (oracle
//! `Entry.update`: a config whose live fields alone changed).
use super::*;
use dsh_cordis::js_bridge::JsRowConfigEdit;

/// The loader while the profile's rows still start. It can hand an edit to a
/// row that already runs; it mounts and disposes nothing.
pub const STARTING_LOADER_SERVICE_KEY: &str = "cordis.startingLoader";

#[derive(Clone)]
pub struct StartingLoader(pub(super) LiveLoader);

impl StartingLoader {
    /// Give the rows named in `required` their composed config. `false` when
    /// one of them does not run yet or would have to start again.
    pub async fn commit(&self, entries: Vec<Value>, required: &[String]) -> Result<bool> {
        let live = &self.0;
        let rows: Vec<Row> = entries
            .into_iter()
            .map(|value| Row::parse(value, live.namespace, &live.base_scope.isolation_realms))
            .collect::<Result<_>>()?;
        if let Some(facts) = &live.facts {
            *facts.configs.write().expect("loader configs poisoned") = collect_loader_configs(&rows);
        }
        let named: Vec<(Row, EvalScope)> = leaf_rows(rows)
            .into_iter()
            .filter(|row| required.contains(&row.id))
            .map(|row| {
                let scope = live.row_scope(&row);
                (row, scope)
            })
            .collect();
        live.commit_edits(&named).await;
        Ok(named.len() == required.len()
            && named.iter().all(|(row, _)| live.rows.mounted_from(&row.id) == Some(row.mounted_from())))
    }
}

/// Rows without their groups, in order.
pub(super) fn leaf_rows(rows: Vec<Row>) -> Vec<Row> {
    let mut leaves = Vec::new();
    let mut stack: Vec<Row> = rows.into_iter().rev().collect();
    while let Some(mut row) = stack.pop() {
        match row.children.take() {
            Some(children) => stack.extend(children.into_iter().rev()),
            None => leaves.push(row),
        }
    }
    leaves
}

impl LiveLoader {
    pub(super) fn row_scope(&self, row: &Row) -> EvalScope {
        let mut scope = self.base_scope.clone();
        scope.merge_context(&self.context);
        scope.isolation_realms.clone_from(&row.realms);
        scope
    }

    /// Hand each running plugin of the worker the edit of its live fields. A
    /// row that takes it counts as mounted with the new config; any other
    /// changed row is left for the caller to remount.
    pub(super) async fn commit_edits(&self, wanted: &[(Row, EvalScope)]) {
        // A preset's rows may share an id with the profile's, which are the
        // ones the worker finds by id.
        if self.facts.is_none() {
            return;
        }
        for (row, scope) in wanted {
            let next = row.mounted_from();
            let Some(mounted) = self.rows.worker_row(&row.id) else { continue };
            if mounted["config"] == next["config"]
                || mounted["name"] != next["name"]
                || mounted["inject"] != next["inject"]
            {
                continue;
            }
            let Ok(resolved) = self.facade.interpolate_value(&row.config, scope).await else { continue };
            let edit = JsRowConfigEdit {
                id: &row.id,
                previous: &mounted["config"],
                config: &row.config,
                resolved: &resolved,
            };
            if self.bridge.commit_row_config(edit).await {
                self.rows.set_mounted_from(&row.id, next);
            }
        }
    }
}

impl LiveRows {
    /// The fields a running worker row was mounted from.
    fn worker_row(&self, id: &str) -> Option<Value> {
        let rows = self.0.lock().expect("live rows poisoned");
        rows.iter()
            .find(|row| row.id == id && matches!(row.kind, ActivationKind::Legacy { .. }))
            .map(|row| row.mounted_from.clone())
    }

    fn set_mounted_from(&self, id: &str, fields: Value) {
        let mut rows = self.0.lock().expect("live rows poisoned");
        if let Some(row) = rows.iter_mut().find(|row| row.id == id) {
            row.mounted_from = fields;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::NodeJsBridge;
    use dsh_prelude::tokio;

    /// `live` is a live field, `fixed` is not. The config `write` changes the
    /// profile while its rows still start.
    const PLUGIN: &str = r#"
const write = Symbol.for('cosmokit.volatile.write');
const live = (value) => { let now = value; return Object.freeze({ get: () => now, [write](next) { now = next; } }); };
export const Config = {
  type: 'object', meta: {}, dict: { live: { type: 'number', meta: { volatile: true } }, fixed: { type: 'number', meta: {} } },
  toJSON() { return {}; },
  '~standard': { vendor: 'schemastery', validate: (config) => ({ value: { live: live(config.live), fixed: config.fixed } }) },
};
export function apply(ctx, config) {
  globalThis.starts = (globalThis.starts ?? 0) + 1;
  globalThis.now = () => [globalThis.starts, config.live.get(), config.fixed];
}
"#;

    struct Resolver(String);

    impl LegacyResolver for Resolver {
        fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
            Ok(Some(LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
        }
    }

    /// Edits a row of the profile from a later row's start.
    struct EditWhileStarting(Value);

    #[async_trait]
    impl Plugin for EditWhileStarting {
        fn name(&self) -> &'static str {
            "edit-while-starting"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            let starting = ctx.get::<StartingLoader>(STARTING_LOADER_SERVICE_KEY).expect("starting loader");
            let named = |id: &str| vec![id.to_owned()];
            assert!(starting.commit(vec![self.0.clone()], &named("plug")).await?);
            // A row that does not run yet cannot take an edit.
            assert!(!starting.commit(vec![json!({"id":"later", "name":"./plugin.mjs"})], &named("later")).await?);
            Ok(())
        }
    }

    struct Editor(Value);

    impl NativeFactory for Editor {
        fn required_services(&self) -> &[String] {
            &[]
        }

        /// After the installed plugins, so that the row it edits runs.
        fn requires_settled_host(&self) -> bool {
            true
        }

        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            Ok(Arc::new(EditWhileStarting(self.0.clone())))
        }
    }

    #[tokio::test]
    async fn an_edit_of_live_fields_does_not_remount_the_row() {
        let dir = std::env::temp_dir().join(format!("dsh-loader-live-fields-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plugin.mjs"), PLUGIN).unwrap();
        let row = |live: Value, fixed: u64| json!({"id":"plug", "name":"./plugin.mjs", "config":{"live":live, "fixed":fixed}});
        let sum = |text: &str| json!({"__jsExpr": text});
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        registry.register("editor", Arc::new(Editor(row(json!(2), 1)))).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let editor = json!({"id":"editor", "name":"editor"});
        let boot = activate(vec![row(json!(1), 1), editor.clone()], &registry, bridge.clone(), EvalScope::default(), &[])
            .await
            .unwrap();
        let now = || async {
            bridge.eval_expression("globalThis.now()", &EvalScope::default()).await.unwrap().into_json()
        };
        assert_eq!(boot.warnings, []);
        assert_eq!(now().await, json!([1, 2, 1]), "edited while the profile started");

        let reload = |plug: Value| boot.live.reconcile(vec![plug, editor.clone()]);
        assert_eq!(reload(row(json!(2), 1)).await.unwrap(), LiveChange::default());
        // The plugin runs on the value of an expression.
        assert_eq!(reload(row(sum("1 + 2"), 1)).await.unwrap(), LiveChange::default());
        assert_eq!(now().await, json!([1, 3, 1]));
        assert_eq!(reload(row(sum("1 + 2"), 1)).await.unwrap(), LiveChange::default());

        let change = reload(row(json!(4), 5)).await.unwrap();
        assert_eq!((change.reloaded, change.added), (vec!["plug".to_owned()], vec!["plug".to_owned()]));
        assert_eq!(now().await, json!([2, 4, 5]), "any other field starts the row again");
        boot.runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
