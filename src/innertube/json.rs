//! Reading deep, loosely typed answers without panics.

use serde_json::Value;

/// `at(value, "/contents/0/musicShelfRenderer")`: a JSON pointer, `None` when any step is missing.
pub fn at<'a>(value: &'a Value, pointer: &str) -> Option<&'a Value> {
    value.pointer(pointer).filter(|found| !found.is_null())
}

pub fn text<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    at(value, pointer)?.as_str()
}

/// The array at `pointer`, empty when missing.
pub fn list<'a>(value: &'a Value, pointer: &str) -> &'a [Value] {
    at(value, pointer)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The first object stored under `key` anywhere inside, depth first.
pub fn find<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map
            .get(key)
            .or_else(|| map.values().find_map(|child| find(child, key))),
        Value::Array(items) => items.iter().find_map(|child| find(child, key)),
        _ => None,
    }
}

/// Every value stored under `key`, in document order.
pub fn find_all<'a>(value: &'a Value, key: &str) -> Vec<&'a Value> {
    fn walk<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
        match value {
            Value::Object(map) => {
                for (name, child) in map {
                    if name == key {
                        out.push(child);
                    } else {
                        walk(child, key, out);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|child| walk(child, key, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, key, &mut out);
    out
}

/// The string under `key`, `None` for anything else.
pub fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

/// The object under `key`.
pub fn object<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|found| found.is_object())
}

/// The object at the end of a chain of keys.
pub fn record<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter()
        .try_fold(value, |current, key| object(current, key))
}

/// The array under `key`, empty when missing.
pub fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The string under `key` without surrounding space; `None` when nothing is left.
pub fn trimmed<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    Some(str_of(value, key)?.trim()).filter(|found| !found.is_empty())
}

/// The first object stored under `key` anywhere inside (`findFirst`).
pub fn find_object<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            object(value, key).or_else(|| map.values().find_map(|child| find_object(child, key)))
        }
        Value::Array(entries) => entries.iter().find_map(|child| find_object(child, key)),
        _ => None,
    }
}

/// Every object in document order; `visit` answering true skips what is inside (`walkRecords`).
pub fn walk_records<'a>(value: &'a Value, visit: &mut impl FnMut(&'a Value) -> bool) {
    match value {
        Value::Object(map) => {
            if !visit(value) {
                map.values().for_each(|child| walk_records(child, visit));
            }
        }
        Value::Array(entries) => entries.iter().for_each(|child| walk_records(child, visit)),
        _ => {}
    }
}
