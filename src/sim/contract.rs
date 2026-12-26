//! What the core and the window program may say to each other: the examples in
//! `tests/line`. The tests of the real window program hold it to the same ones.

use serde_json::Value;
use std::sync::LazyLock;

static EXAMPLES: LazyLock<Vec<Value>> = LazyLock::new(|| {
    let file = |text| serde_json::from_str::<Value>(text).unwrap();
    let [told, mut said] = [file(include_str!("../../tests/line/to-window.json")), file(include_str!("../../tests/line/from-window.json"))];
    [told, said["commands"].take(), said["answers"].take()].iter().flat_map(|list| list.as_array().unwrap()).cloned().collect()
});

pub fn commands() -> impl Iterator<Item = &'static Value> {
    EXAMPLES.iter().filter(|example| example["do"].is_string())
}

#[track_caller]
pub fn check(line: &Value) {
    let place = misfit(line, &EXAMPLES.iter().collect::<Vec<_>>());
    assert!(place.is_none(), "no example in tests/line looks like {} in {line}", place.unwrap());
}

/// Where a value has other names or types than all of the examples.
fn misfit(value: &Value, examples: &[&Value]) -> Option<String> {
    let deeper = |name: String, value, alike: Vec<&Value>| misfit(value, &alike).map(|place| format!("{name} {place}"));
    match value {
        Value::Object(fields) => {
            let alike: Vec<_> = examples.iter().filter_map(|e| e.as_object()).filter(|e| e.keys().eq(fields.keys()) && e.get("do") == fields.get("do")).collect();
            if alike.is_empty() {
                return Some(value.to_string());
            }
            fields.iter().find_map(|(name, value)| deeper(name.clone(), value, alike.iter().map(|e| &e[name]).collect()))
        }
        Value::Array(list) if examples.iter().any(|e| e.is_array()) => {
            let alike: Vec<_> = examples.iter().filter_map(|e| e.as_array()).flatten().collect();
            list.iter().enumerate().find_map(|(at, value)| deeper(at.to_string(), value, alike.clone()))
        }
        _ => (!examples.iter().any(|e| std::mem::discriminant(*e) == std::mem::discriminant(value))).then(|| value.to_string()),
    }
}
