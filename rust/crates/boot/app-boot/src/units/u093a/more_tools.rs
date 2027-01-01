//! The host's side of `dsh_llm_llm::more_tools`: it tells a model about one
//! of the tools that its tool list only names.
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::contracts::{
    ContentBlock, HarnessError, ToolDefinition, ToolOutputDefinition, ToolRunContext,
};
use dsh_llm_llm::more_tools::{DESCRIPTION, NAME, is_rare, manual, parameters};
use dsh_prelude::serde_json::{Map, Value, json};
use std::sync::Arc;

fn answer(registry: &ToolRegistry, args: &Value, exec: &ToolRunContext) -> Result<Value, HarnessError> {
    let refuse = |message: String| HarnessError { message, code: None, name: Some("Error".into()), reason: None };
    let Some(name) = args["tool"].as_str() else {
        return Err(refuse(format!("{NAME} needs the name of a tool as `tool`")));
    };
    let scope = exec.agent.as_ref().map(|agent| agent.scope_key());
    let admitted = exec.tool_set.as_ref().map(|set| set.definitions_for(scope.as_ref())).unwrap_or_default();
    let tool = admitted.into_iter().find(|tool| tool.name == name).or_else(|| registry.get(name, scope));
    match tool {
        Some(tool) if is_rare(name) => {
            let text = manual(&tool.schema());
            let ignored = !args["args"].is_null();
            Ok(json!(if ignored { format!("Nothing ran, because `args` is not an object.\n\n{text}") } else { text }))
        }
        Some(_) if name != NAME => Err(refuse(format!("{name} is in your tool list; call it directly"))),
        _ => Err(refuse(format!("{NAME} has no tool \"{name}\""))),
    }
}

pub(super) fn definition(registry: &ToolRegistry) -> ToolDefinition {
    let registry = registry.clone();
    ToolDefinition {
        name: NAME.into(),
        description: DESCRIPTION.into(),
        parameters: parameters().as_object().cloned().expect("a schema is an object"),
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: json!({ "type": "string" }),
            render: Arc::new(|_args, value| {
                let text = value.as_str().unwrap_or_default().to_owned();
                Ok(vec![ContentBlock::Text { text, extra: Map::new() }])
            }),
            presentation_meta: None,
        },
        execute: Arc::new(move |args: Value, exec: ToolRunContext| {
            let result = answer(&registry, &args, &exec);
            Box::pin(async move { result })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: Some(Arc::new(|_| true)),
        present_call: None,
        present_result: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core_tools::units::u022b::{ToolExecutionInput, ToolSignal};

    #[tokio::test]
    async fn it_describes_what_the_list_only_names() {
        let registry = ToolRegistry::new();
        let mut kept = vec![registry.register(Arc::new(definition(&registry))).unwrap()];
        for name in ["workflow", "bash"] {
            let mut tool = definition(&registry);
            (tool.name, tool.description) = (name.into(), format!("All about {name}"));
            kept.push(registry.register(Arc::new(tool)).unwrap());
        }
        let ask = async |args: Value| {
            let result = registry.execute_input(ToolExecutionInput::root("call", NAME, args, ToolSignal::new())).await;
            result.error.map_or_else(|| Ok(result.value.unwrap()), |error| Err(error.message))
        };
        let about = ask(json!({ "tool": "workflow" })).await.unwrap();
        let about = about.as_str().unwrap();
        assert!(about.starts_with("All about workflow\n\nParameters: {"), "{about}");
        assert!(about.ends_with("Run it with more_tools: {\"tool\":\"workflow\",\"args\":{…}}"), "{about}");
        let ignored = ask(json!({ "tool": "workflow", "args": "x" })).await.unwrap();
        assert!(ignored.as_str().unwrap().starts_with("Nothing ran"));
        assert_eq!(ask(json!({ "tool": "bash" })).await.unwrap_err(), "bash is in your tool list; call it directly");
        assert_eq!(ask(json!({ "tool": "github_read" })).await.unwrap_err(), "more_tools has no tool \"github_read\"");
        assert!(ask(json!({})).await.is_err());
    }
}
