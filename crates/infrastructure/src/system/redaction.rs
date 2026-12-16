//! 日志与诊断脱敏工具：敏感字段值不得进入普通日志/诊断包。

use serde_json::Value;

pub const REDACTED: &str = "[REDACTED]";

const SENSITIVE_KEY_PARTS: &[&str] = &[
    "cookie",
    "token",
    "password",
    "passwd",
    "secret",
    "authorization",
    "credential",
    "private_key",
    "privatekey",
    "dek",
    "localstorage",
    "sessionstorage",
];

pub fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SENSITIVE_KEY_PARTS.iter().any(|part| lower.contains(part))
}

/// 递归脱敏 JSON 值（用于诊断包、审计详情与日志字段）。
pub fn redact_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (key, val) in map {
                if is_sensitive_key(key) {
                    out.insert(key.clone(), Value::String(REDACTED.to_string()));
                } else {
                    out.insert(key.clone(), redact_json(val));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_json).collect()),
        other => other.clone(),
    }
}

/// 文本脱敏：处理 `Cookie: ...`、`token=...` 等常见键值片段。
pub fn sanitize_text(input: &str) -> String {
    input
        .lines()
        .map(sanitize_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn sanitize_line(line: &str) -> String {
    for sep in [':', '='] {
        if let Some(idx) = line.find(sep) {
            let key = line[..idx].trim();
            let key = key
                .rsplit([' ', '{', ','])
                .next()
                .unwrap_or(key)
                .trim_matches('"');
            if is_sensitive_key(key) && !key.is_empty() {
                let sep_end = idx + sep.len_utf8();
                let rest = &line[sep_end..];
                let gap = rest.len() - rest.trim_start().len();
                return format!("{}{}", &line[..sep_end + gap], REDACTED);
            }
        }
    }
    line.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_sensitive_json_fields() {
        let input = serde_json::json!({
            "name": "session-1",
            "cookie": "sid=abc",
            "nested": { "accessToken": "zzz", "safe": 1 },
            "items": [{ "localStorage": "secret" }]
        });
        let out = redact_json(&input);
        assert_eq!(out["name"], "session-1");
        assert_eq!(out["cookie"], REDACTED);
        assert_eq!(out["nested"]["accessToken"], REDACTED);
        assert_eq!(out["nested"]["safe"], 1);
        assert_eq!(out["items"][0]["localStorage"], REDACTED);
    }

    #[test]
    fn redacts_sensitive_text_lines() {
        let text = "Cookie: sid=abc\nuser=alice\ntoken=xyz";
        let out = sanitize_text(text);
        assert_eq!(out, "Cookie: [REDACTED]\nuser=alice\ntoken=[REDACTED]");
    }
}
