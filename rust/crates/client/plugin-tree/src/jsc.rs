use crate::{Error, Kind, Node};
use std::{
    collections::HashSet,
    ffi::c_void,
    marker::PhantomData,
    ptr::{self, NonNull},
    rc::Rc,
    slice,
};

type Context = *mut c_void;
type Object = *mut c_void;
type Value = *const c_void;

#[link(name = "JavaScriptCore", kind = "framework")]
unsafe extern "C" {
    fn JSGlobalContextCreate(class: *mut c_void) -> Context;
    fn JSGlobalContextRelease(context: Context);
    fn JSStringCreateWithCharacters(chars: *const u16, count: usize) -> *mut c_void;
    fn JSStringGetCharactersPtr(string: *mut c_void) -> *const u16;
    fn JSStringGetLength(string: *mut c_void) -> usize;
    fn JSStringRelease(string: *mut c_void);
    fn JSEvaluateScript(
        context: Context,
        script: *mut c_void,
        this: Object,
        url: *mut c_void,
        line: i32,
        exception: *mut Value,
    ) -> Value;
    fn JSValueProtect(context: Context, value: Value);
    fn JSValueUnprotect(context: Context, value: Value);
    fn JSValueIsArray(context: Context, value: Value) -> bool;
    fn JSValueIsObject(context: Context, value: Value) -> bool;
    fn JSValueIsNumber(context: Context, value: Value) -> bool;
    fn JSValueIsString(context: Context, value: Value) -> bool;
    fn JSValueToNumber(context: Context, value: Value, exception: *mut Value) -> f64;
    fn JSValueToStringCopy(context: Context, value: Value, exception: *mut Value) -> *mut c_void;
    fn JSObjectGetProperty(
        context: Context,
        object: Object,
        name: *mut c_void,
        exception: *mut Value,
    ) -> Value;
    fn JSObjectGetPropertyAtIndex(
        context: Context,
        object: Object,
        index: u32,
        exception: *mut Value,
    ) -> Value;
}

const MAX_SOURCE_BYTES: usize = 1024 * 1024;
const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 8192;
const MAX_STRING_UNITS: usize = 4096;

struct JsString(NonNull<c_void>);

impl JsString {
    fn new(value: &str) -> Self {
        let utf16: Vec<_> = value.encode_utf16().collect();
        // JSC copies the UTF-16 buffer; the Rust allocation may be dropped.
        let raw = unsafe { JSStringCreateWithCharacters(utf16.as_ptr(), utf16.len()) };
        Self(NonNull::new(raw).expect("JSC string allocation"))
    }

    fn text(&self) -> Result<String, Error> {
        // The returned buffer is borrowed from this retained JSString.
        let len = unsafe { JSStringGetLength(self.0.as_ptr()) };
        if len > MAX_STRING_UNITS {
            return Err(Error::TreeTooLarge);
        }
        if len == 0 {
            return Ok(String::new());
        }
        let units =
            unsafe { slice::from_raw_parts(JSStringGetCharactersPtr(self.0.as_ptr()), len) };
        String::from_utf16(units).map_err(|_| Error::InvalidField("UTF-16"))
    }
}

impl Drop for JsString {
    fn drop(&mut self) {
        unsafe { JSStringRelease(self.0.as_ptr()) };
    }
}

struct Keys {
    length: JsString,
    key: JsString,
    kind: JsString,
    children: JsString,
    text: JsString,
    label: JsString,
    action: JsString,
}

/// Owns one independent JSC context. Keep it on its creating thread.
pub struct Runtime {
    context: NonNull<c_void>,
    keys: Keys,
    _thread_bound: PhantomData<Rc<()>>,
}

/// A protected JS return value. Consuming it extracts a Rust-owned forest.
pub struct Evaluation<'a>(Root<'a>);

struct Root<'a> {
    runtime: &'a Runtime,
    value: Value,
}

impl<'a> Root<'a> {
    fn new(runtime: &'a Runtime, value: Value) -> Self {
        // The value belongs to this context and is non-null. Protection keeps
        // getter results live across any further JSC calls during extraction.
        unsafe { JSValueProtect(runtime.context.as_ptr(), value) };
        Self { runtime, value }
    }
}

impl Drop for Root<'_> {
    fn drop(&mut self) {
        unsafe { JSValueUnprotect(self.runtime.context.as_ptr(), self.value) };
    }
}

impl Runtime {
    pub fn new() -> Result<Self, Error> {
        let context = NonNull::new(unsafe { JSGlobalContextCreate(ptr::null_mut()) })
            .ok_or(Error::ContextCreation)?;
        Ok(Self {
            context,
            keys: Keys {
                length: JsString::new("length"),
                key: JsString::new("key"),
                kind: JsString::new("kind"),
                children: JsString::new("children"),
                text: JsString::new("text"),
                label: JsString::new("label"),
                action: JsString::new("action"),
            },
            _thread_bound: PhantomData,
        })
    }

    /// Evaluate a trusted script whose completion value is an array of nodes.
    pub fn evaluate(&mut self, source: &str) -> Result<Evaluation<'_>, Error> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(Error::ScriptTooLarge);
        }
        let source = JsString::new(source);
        let mut exception = ptr::null();
        let value = unsafe {
            JSEvaluateScript(
                self.context.as_ptr(),
                source.0.as_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut exception,
            )
        };
        if !exception.is_null() || value.is_null() {
            return Err(Error::ScriptException);
        }
        Ok(Evaluation(Root::new(self, value)))
    }

    fn property(&self, object: &Root<'_>, name: &JsString) -> Result<Value, Error> {
        let mut exception = ptr::null();
        // Callers validate that this protected value is an object first.
        let value = unsafe {
            JSObjectGetProperty(
                self.context.as_ptr(),
                object.value.cast_mut(),
                name.0.as_ptr(),
                &mut exception,
            )
        };
        property_result(value, exception)
    }

    fn string_field(
        &self,
        object: &Root<'_>,
        name: &JsString,
        field: &'static str,
    ) -> Result<String, Error> {
        let value = self.property(object, name)?;
        let context = self.context.as_ptr();
        if !unsafe { JSValueIsString(context, value) } {
            return Err(Error::InvalidField(field));
        }
        // No coercion or JS callback occurs for a value already of string type.
        let raw = unsafe { JSValueToStringCopy(context, value, ptr::null_mut()) };
        JsString(NonNull::new(raw).ok_or(Error::InvalidField(field))?).text()
    }

    fn forest(
        &self,
        array: Root<'_>,
        depth: usize,
        budget: &mut usize,
    ) -> Result<Vec<Node>, Error> {
        let context = self.context.as_ptr();
        if !unsafe { JSValueIsArray(context, array.value) } {
            return Err(Error::InvalidField("node array"));
        }
        let len = self.property(&array, &self.keys.length)?;
        if !unsafe { JSValueIsNumber(context, len) } {
            return Err(Error::InvalidField("array length"));
        }
        let len = unsafe { JSValueToNumber(context, len, ptr::null_mut()) };
        if !len.is_finite() || len < 0.0 || len.fract() != 0.0 {
            return Err(Error::InvalidField("array length"));
        }
        if len > *budget as f64 || (depth > MAX_DEPTH && len != 0.0) {
            return Err(Error::TreeTooLarge);
        }
        *budget -= len as usize;
        let mut nodes = Vec::with_capacity(len as usize);
        for index in 0..len as u32 {
            let mut exception = ptr::null();
            let value = unsafe {
                JSObjectGetPropertyAtIndex(context, array.value.cast_mut(), index, &mut exception)
            };
            let value = property_result(value, exception)?;
            if !unsafe { JSValueIsObject(context, value) } {
                return Err(Error::InvalidField("node"));
            }
            nodes.push(self.node(Root::new(self, value), depth, budget)?);
        }
        let mut keys = HashSet::with_capacity(nodes.len());
        if nodes.iter().any(|node| !keys.insert(node.key.as_str())) {
            return Err(Error::DuplicateKey);
        }
        Ok(nodes)
    }

    fn node(&self, object: Root<'_>, depth: usize, budget: &mut usize) -> Result<Node, Error> {
        let key = self.string_field(&object, &self.keys.key, "key")?;
        if key.is_empty() {
            return Err(Error::InvalidField("key"));
        }
        let kind = match self
            .string_field(&object, &self.keys.kind, "kind")?
            .as_str()
        {
            "stack" => {
                let children = self.property(&object, &self.keys.children)?;
                Kind::Stack(self.forest(Root::new(self, children), depth + 1, budget)?)
            }
            "text" => Kind::Text(self.string_field(&object, &self.keys.text, "text")?),
            "button" => {
                let action = self.string_field(&object, &self.keys.action, "action")?;
                if action.is_empty() {
                    return Err(Error::InvalidField("action"));
                }
                Kind::Button {
                    label: self.string_field(&object, &self.keys.label, "label")?,
                    action,
                }
            }
            _ => return Err(Error::InvalidField("kind")),
        };
        Ok(Node { key, kind })
    }
}

fn property_result(value: Value, exception: Value) -> Result<Value, Error> {
    if !exception.is_null() || value.is_null() {
        Err(Error::PropertyException)
    } else {
        Ok(value)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { JSGlobalContextRelease(self.context.as_ptr()) };
    }
}

impl Evaluation<'_> {
    pub fn extract(self) -> Result<Vec<Node>, Error> {
        let mut budget = MAX_NODES;
        self.0.runtime.forest(self.0, 1, &mut budget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_and_keeps_state_only_in_its_own_context() {
        let mut runtime = Runtime::new().unwrap();
        let render = r#"function render() { return [{
            key: 'group', kind: 'stack', children: [
                {key: 'text', kind: 'text', text: '🍃' + count},
                {key: 'button', kind: 'button', label: 'Add', action: 'increment'}
            ]
        }] }
        let count = 1; render()"#;
        let first = runtime.evaluate(render).unwrap().extract().unwrap();
        assert_eq!(
            first,
            vec![Node {
                key: "group".into(),
                kind: Kind::Stack(vec![
                    Node {
                        key: "text".into(),
                        kind: Kind::Text("🍃1".into())
                    },
                    Node {
                        key: "button".into(),
                        kind: Kind::Button {
                            label: "Add".into(),
                            action: "increment".into()
                        }
                    },
                ]),
            }]
        );
        let updated = runtime
            .evaluate("count++; render()")
            .unwrap()
            .extract()
            .unwrap();
        let Kind::Stack(children) = &updated[0].kind else {
            panic!("expected stack")
        };
        assert_eq!(children[0].kind, Kind::Text("🍃2".into()));
        let mut other = Runtime::new().unwrap();
        assert!(matches!(
            other.evaluate("render()"),
            Err(Error::ScriptException)
        ));
    }

    #[test]
    fn rejects_invalid_values_without_coercing_them() {
        let mut runtime = Runtime::new().unwrap();
        for (source, error) in [
            ("{}", Error::InvalidField("node array")),
            ("[null]", Error::InvalidField("node")),
            ("[{key: '', kind: 'text'}]", Error::InvalidField("key")),
            ("[{key: 'x', kind: 'image'}]", Error::InvalidField("kind")),
            (
                "[{key: 'x', kind: 'text', text: 12}]",
                Error::InvalidField("text"),
            ),
            (
                "[{key: 'x', kind: 'button', label: 'Add', action: ''}]",
                Error::InvalidField("action"),
            ),
            (
                "Array(2).fill({key: 'x', kind: 'text', text: 'hi'})",
                Error::DuplicateKey,
            ),
            ("[{get key() { throw 1 }}]", Error::PropertyException),
        ] {
            assert_eq!(
                runtime.evaluate(source).unwrap().extract(),
                Err(error),
                "{source}"
            );
        }
    }

    #[test]
    fn bounds_the_complete_forest_strings_and_source() {
        let mut runtime = Runtime::new().unwrap();
        for source in [
            format!("Array({})", MAX_NODES + 1),
            format!(
                "[{{key: 'x', kind: 'text', text: 'y'.repeat({})}}]",
                MAX_STRING_UNITS + 1
            ),
            "let x = {key: 'x', kind: 'stack'}; x.children = [x]; [x]".into(),
        ] {
            assert_eq!(
                runtime.evaluate(&source).unwrap().extract(),
                Err(Error::TreeTooLarge)
            );
        }
        assert!(matches!(
            runtime.evaluate(&" ".repeat(MAX_SOURCE_BYTES + 1)),
            Err(Error::ScriptTooLarge),
        ));
    }
}
