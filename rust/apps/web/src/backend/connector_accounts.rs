//! The registry stays in the JS worker. Its Typert bindings aren't loaded by
//! the native dispatcher, so enforce the small public wire surface here.
use super::{InvocationDescriptor, RemoteFailure, StrictCodec, TypertCodec, Value, failure};
use std::sync::Arc;

#[derive(Debug)]
struct AccountString;

impl StrictCodec for AccountString {
    fn parse(&self, value: Value) -> Result<Value, String> {
        if value.is_string() {
            Ok(value)
        } else {
            Err("expected string".into())
        }
    }
    fn encode(&self, value: Value) -> Result<Value, String> {
        self.parse(value)
    }
    fn type_symbol(&self) -> &str {
        "string"
    }
}

pub(super) fn strict_contract(descriptor: &mut InvocationDescriptor) {
    for field in &mut descriptor.parameters {
        field.accepts_undefined = false;
        field.codec = TypertCodec::Strict(Arc::new(AccountString));
    }
    match descriptor.method.as_str() {
        "start" => descriptor.result = TypertCodec::Strict(Arc::new(AccountString)),
        "cancel" => descriptor.result = TypertCodec::Void,
        _ => {}
    }
}

fn invalid() -> RemoteFailure {
    failure("gateway/result-invalid", "invalid connectorAccounts result")
}

// Direct dispatcher clients bypass the carrier's output codec. Check the
// worker result here too. The bridge represents JS undefined as JSON null.
pub(super) fn unary(method: &str, value: Value) -> Result<Value, RemoteFailure> {
    match method {
        "start" if value.is_string() => Ok(value),
        "cancel" if value.is_null() => Ok(value),
        _ => Err(invalid()),
    }
}

// Mirror rc.4's z.object projection, including stripping unknown fields at
// every level. Never hand an unprojected source/account/result to the page.
type Check = fn(&mut Value) -> bool;
fn object(value: &mut Value, fields: &[(&str, Check)]) -> bool {
    let Some(map) = value.as_object_mut() else {
        return false;
    };
    map.retain(|name, _| {
        fields
            .iter()
            .any(|(field, _)| field.trim_end_matches('?') == name)
    });
    fields.iter().all(
        |(field, check)| match map.get_mut(field.trim_end_matches('?')) {
            Some(item) => check(item),
            None => field.ends_with('?'),
        },
    )
}
fn string(v: &mut Value) -> bool {
    v.is_string()
}
fn text(v: &mut Value) -> bool {
    v.is_string()
        || v.as_object()
            .is_some_and(|m| m.contains_key("en") && m.values().all(Value::is_string))
}
fn list(v: &mut Value, check: Check) -> bool {
    v.as_array_mut()
        .is_some_and(|items| items.iter_mut().all(check))
}
fn start(v: &mut Value) -> bool {
    object(
        v,
        &[
            ("kind", |k| k.as_str() == Some("start")),
            ("operation", string),
        ],
    )
}
fn command(v: &mut Value) -> bool {
    match v["kind"].as_str() {
        Some("start") => start(v),
        Some("open" | "cancel") => object(v, &[("kind", string)]),
        _ => false,
    }
}
fn button(v: &mut Value) -> bool {
    object(
        v,
        &[
            ("label", text),
            ("command", command),
            ("variant?", |v| {
                matches!(v.as_str(), Some("primary" | "ghost"))
            }),
            ("confirm?", |v| {
                object(v, &[("title", text), ("body", text), ("label", text)])
            }),
        ],
    )
}
fn display(v: &mut Value) -> bool {
    object(
        v,
        &[
            ("phase", |v| {
                matches!(
                    v.as_str(),
                    Some("checking" | "connecting" | "connected" | "disconnected" | "unavailable")
                )
            }),
            ("status", text),
            ("badge?", text),
            ("buttons", |v| list(v, button)),
            ("connect?", start),
            ("detail?", text),
            ("notes", |v| {
                list(v, |v| object(v, &[("text", text), ("button?", button)]))
            }),
            ("failure?", |v| {
                object(v, &[("text", text), ("details?", |v| list(v, string))])
            }),
        ],
    )
}
fn entry(v: &mut Value) -> bool {
    object(
        v,
        &[
            ("key", string),
            ("packageName?", string),
            ("copy", |v| {
                object(
                    v,
                    &[
                        ("title", text),
                        ("hint", text),
                        ("activation", |v| {
                            object(v, &[("title", text), ("body", text), ("connect", text)])
                        }),
                    ],
                )
            }),
            ("display", display),
            ("operation?", |v| {
                object(v, &[("id", string), ("authorizationUrl?", string)])
            }),
            ("result?", |v| {
                object(v, &[("id", string), ("notice?", text)])
            }),
        ],
    )
}
pub(super) fn view(mut value: Value) -> Result<Value, RemoteFailure> {
    object(&mut value, &[("accounts", |v| list(v, entry))])
        .then_some(value)
        .ok_or_else(invalid)
}

#[cfg(test)]
mod tests;
