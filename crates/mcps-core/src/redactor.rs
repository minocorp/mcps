use serde_json::{Map, Value};

const SENSITIVE_SUBSTRINGS: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "apikey",
    "api_key",
    "authorization",
    "cookie",
    "credential",
    "private_key",
    "client_secret",
];

const MAX_STRING_LEN: usize = 512;

pub fn redact_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if is_sensitive_key(k) {
                    out.insert(k.clone(), Value::String("[REDACTED]".to_owned()));
                } else {
                    out.insert(k.clone(), redact_value(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        Value::String(s) if s.chars().count() > MAX_STRING_LEN => {
            let truncated: String = s.chars().take(MAX_STRING_LEN).collect();
            Value::String(format!("{truncated}...[truncated]"))
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => value.clone(),
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SENSITIVE_SUBSTRINGS
        .iter()
        .any(|needle| lower.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_nested_secrets() {
        let input = serde_json::json!({
            "order_id": "ord_123",
            "api_key": "sk_live_123",
            "nested": {
                "Authorization": "Bearer abc",
                "safe": "hello"
            }
        });
        let redacted = redact_value(&input);
        assert_eq!(redacted.get("order_id").unwrap(), "ord_123");
        assert_eq!(redacted.get("api_key").unwrap(), "[REDACTED]");
        assert_eq!(
            redacted
                .get("nested")
                .unwrap()
                .get("Authorization")
                .unwrap(),
            "[REDACTED]"
        );
        assert_eq!(
            redacted.get("nested").unwrap().get("safe").unwrap(),
            "hello"
        );
    }
}
