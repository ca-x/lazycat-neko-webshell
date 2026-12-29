// Shared with the native desktop plugin. No HTTP client, credentials, tool
// dispatch, terminal access or application runtime belongs in this module.
use serde_json::Value;

#[derive(Debug)]
pub(super) struct SseEvent {
    pub(super) event: String,
    pub(super) data: String,
}

pub(super) fn parse_model_ids(value: &Value) -> Vec<String> {
    let mut models = Vec::new();
    collect_model_ids(value, &mut models);
    models
}

fn collect_model_ids(value: &Value, models: &mut Vec<String>) {
    if let Some(model) = model_id_from_value(value) {
        models.push(model.to_owned());
    }
    if let Some(items) = value.as_array() {
        collect_model_array(items, models);
        return;
    }
    let Some(object) = value.as_object() else {
        return;
    };
    for key in ["data", "models", "available_models", "availableModels"] {
        let Some(child) = object.get(key) else {
            continue;
        };
        if let Some(items) = child.as_array() {
            collect_model_array(items, models);
        } else {
            collect_model_ids(child, models);
        }
    }
}

fn collect_model_array(items: &[Value], models: &mut Vec<String>) {
    for item in items {
        if let Some(model) = model_id_from_value(item) {
            models.push(model.to_owned());
        } else {
            collect_model_ids(item, models);
        }
    }
}

fn model_id_from_value(value: &Value) -> Option<&str> {
    let raw = value.as_str().or_else(|| {
        let object = value.as_object()?;
        ["id", "name", "model"]
            .iter()
            .find_map(|key| object.get(*key).and_then(Value::as_str))
    })?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

pub(super) fn parse_openai_chat_delta(data: &str) -> Option<String> {
    let value = serde_json::from_str::<Value>(data).ok()?;
    value
        .get("choices")?
        .get(0)?
        .get("delta")?
        .get("content")?
        .as_str()
        .map(ToOwned::to_owned)
}

pub(super) fn parse_openai_chat_message_content(value: &Value) -> String {
    value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

pub(super) fn parse_openai_response_text(value: &Value) -> String {
    if let Some(text) = value.get("output_text").and_then(Value::as_str) {
        return text.trim().to_owned();
    }
    value
        .get("output")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|item| {
            item.get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter_map(|content| content.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("")
        .trim()
        .to_owned()
}

pub(super) fn parse_anthropic_message_text(value: &Value) -> String {
    value
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|item| item.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("")
        .trim()
        .to_owned()
}

pub(super) fn parse_openai_response_text_delta(event: &SseEvent) -> Option<String> {
    let value = serde_json::from_str::<Value>(&event.data).ok()?;
    if event_type(&value, event) != "response.output_text.delta" {
        return None;
    }
    value
        .get("delta")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

pub(super) fn parse_anthropic_text_delta(event: &SseEvent) -> Option<String> {
    if event.event != "content_block_delta" {
        return None;
    }
    let value = serde_json::from_str::<Value>(&event.data).ok()?;
    let delta = value.get("delta")?;
    if delta.get("type").and_then(Value::as_str) != Some("text_delta") {
        return None;
    }
    delta
        .get("text")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

pub(super) fn event_type<'a>(value: &'a Value, event: &'a SseEvent) -> &'a str {
    value
        .get("type")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or(&event.event)
}

pub(super) fn redact_sensitive(input: &str) -> String {
    // Do not split/rejoin words: indentation in shell snippets, YAML or
    // Python is part of the question. Preserve even tabs and blank lines.
    let mut result = String::with_capacity(input.len());
    let mut in_key = false;
    for line in input.split_inclusive('\n') {
        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY-----") {
            in_key = true;
        }
        if in_key || line.contains("-----BEGIN") || line.contains("PRIVATE KEY-----") {
            result.push_str("[REDACTED private key material]");
            if line.ends_with('\n') {
                result.push('\n');
            }
            if line.contains("-----END") && line.contains("PRIVATE KEY-----") {
                in_key = false;
            }
            continue;
        }
        for chunk in line.split_inclusive(char::is_whitespace) {
            let part = chunk.trim_end();
            let lower = part.to_ascii_lowercase();
            if part.starts_with("sk-")
                || part.starts_with("ghp_")
                || part.starts_with("github_pat_")
                || part.starts_with("eyJ")
                || lower.starts_with("passwd=")
                || lower.starts_with("password=")
                || lower.starts_with("token=")
                || lower.starts_with("api_key=")
                || lower.starts_with("--password=")
                || lower == "-p"
                || lower.starts_with("-p=")
            {
                result.push_str("[REDACTED]");
                result.push_str(&chunk[part.len()..]);
            } else {
                result.push_str(chunk);
            }
        }
    }
    result
}

#[cfg(test)]
#[test]
fn preserves_code_layout_while_masking_sensitive_text() {
    let snippet = "if ok:\n    print('a  b')\n\n\tvalue  =    token=private\r\n";
    assert_eq!(
        redact_sensitive(snippet),
        snippet.replace("token=private", "[REDACTED]")
    );
    let block = "-----BEGIN PRIVATE KEY-----\nexample content\n-----END PRIVATE KEY-----\nend";
    let masked = redact_sensitive(block);
    assert!(!masked.contains("example content"));
    assert!(masked.ends_with("\nend"));
}

pub(super) fn chat_completions_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_owned()
    } else if let Some(prefix) = trimmed.strip_suffix("/models") {
        format!("{prefix}/chat/completions")
    } else {
        format!("{trimmed}/chat/completions")
    }
}

pub(super) fn responses_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/responses") {
        trimmed.to_owned()
    } else if let Some(prefix) = trimmed.strip_suffix("/models") {
        format!("{prefix}/responses")
    } else {
        format!("{trimmed}/responses")
    }
}

pub(super) fn messages_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/messages") {
        trimmed.to_owned()
    } else if let Some(prefix) = trimmed.strip_suffix("/models") {
        format!("{prefix}/messages")
    } else {
        format!("{trimmed}/messages")
    }
}

pub(super) fn models_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    for suffix in ["/chat/completions", "/responses", "/messages"] {
        if let Some(prefix) = trimmed.strip_suffix(suffix) {
            return format!("{prefix}/models");
        }
    }
    if trimmed.ends_with("/models") {
        trimmed.to_owned()
    } else {
        format!("{trimmed}/models")
    }
}

pub(super) fn parse_sse_event(source: &str) -> Option<SseEvent> {
    let mut event = String::from("message");
    let mut data = Vec::new();
    for line in source.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with(':') {
            continue;
        }
        if let Some(value) = line.strip_prefix("event:") {
            value.trim().clone_into(&mut event);
        } else if let Some(value) = line.strip_prefix("data:") {
            data.push(value.trim_start().to_owned());
        }
    }
    if data.is_empty() {
        return None;
    }
    Some(SseEvent {
        event,
        data: data.join("\n"),
    })
}
