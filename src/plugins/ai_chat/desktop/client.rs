use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use reqwest::{Client, Response, Url, redirect};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Snapshot, wire};

const SYSTEM: &str = "你是小橘终端桌面版的 AI 助手。你看不到终端内容，不能执行命令。只依据用户提供的对话回答，不声称已执行操作。";
const BAD_REPLY: &str = "未收到有效的模型回复，请检查服务地址、协议和模型。";
const INTERRUPTED: &str = "回复中断，请重试。";
const TOO_LONG: &str = "回复过长，请缩小问题范围后重试。";
const MAX_BODY: usize = 2 * 1024 * 1024;
const MAX_FRAME: usize = 256 * 1024;
const MAX_TEXT: usize = 64 * 1024;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Provider {
    Openai,
    OpenaiResponses,
    Anthropic,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    user: String,
    assistant: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    provider: Provider,
    base_url: String,
    api_key: String,
    model: String,
    input: Option<String>,
    history: Option<Vec<Turn>>,
}

pub(super) struct Request {
    provider: Provider,
    url: Url,
    auth: Option<HeaderValue>,
    body: Option<Value>,
    chat: bool,
}

fn model_id(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 256 && !name.contains(char::is_control)
}

pub(super) fn prepare(operation: &str, payload: &[u8]) -> Option<Request> {
    let Options {
        provider,
        base_url,
        api_key,
        model,
        input,
        history,
    } = serde_json::from_slice(payload).ok()?;
    let base = base_url.trim();
    let parsed = Url::parse(base).ok()?;
    let authority = base.split_once("://")?.1.split('/').next()?;
    let host = parsed.host_str()?;
    // Do not accept abbreviated/decimal IPv4 or other URL normalizations as
    // an explicit choice of plaintext local service.
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]")
        && authority
            .to_ascii_lowercase()
            .strip_prefix(host)
            .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(':'));
    if authority.is_empty()
        || base.len() > 2048
        || base.contains(char::is_control)
        || base.contains(['@', '\\'])
        || base.contains(char::is_whitespace)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !(parsed.scheme() == "https" || local && parsed.scheme() == "http")
    {
        return None;
    }
    let key = api_key.trim();
    let auth = if key.is_empty() {
        if !local {
            return None;
        }
        None
    } else {
        if key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return None;
        }
        let mut value = if provider == Provider::Anthropic {
            HeaderValue::from_str(key)
        } else {
            HeaderValue::from_str(&format!("Bearer {key}"))
        }
        .ok()?;
        value.set_sensitive(true);
        Some(value)
    };
    let chat = operation == "chat";
    if !chat && (input.is_some() || history.is_some()) {
        return None;
    }
    let base = parsed.as_str();
    if operation == "models" {
        return Some(Request {
            provider,
            url: Url::parse(&wire::models_endpoint(base)).ok()?,
            auth,
            body: None,
            chat,
        });
    }
    if !model_id(&model) {
        return None;
    }
    let model = model.trim();
    let mut messages = vec![];
    if chat && provider == Provider::Openai {
        messages.push(json!({"role": "system", "content": SYSTEM}));
    }
    if chat {
        let input = input?;
        let history = history.unwrap_or_default();
        if history.len() > 6 || input.trim().is_empty() || input.len() > 16 * 1024 {
            return None;
        }
        for Turn { user, assistant } in history {
            if user.trim().is_empty() || assistant.trim().is_empty() {
                return None;
            }
            messages.push(json!({"role":"user", "content":wire::redact_sensitive(&user)}));
            messages.push(json!({"role":"assistant", "content":assistant}));
        }
        messages.push(json!({"role":"user", "content":wire::redact_sensitive(&input)}));
    } else {
        messages.push(json!({"role":"user", "content":"Reply with OK."}));
    }
    let mut body = json!({"model": model, "stream": chat});
    let endpoint = match provider {
        Provider::Openai => {
            body["messages"] = messages.into();
            wire::chat_completions_endpoint(base)
        }
        Provider::OpenaiResponses => {
            body["input"] = messages.into();
            body["store"] = false.into();
            if chat {
                body["instructions"] = SYSTEM.into();
            }
            wire::responses_endpoint(base)
        }
        Provider::Anthropic => {
            body["messages"] = messages.into();
            body["max_tokens"] = if chat { 4096 } else { 16 }.into();
            if chat {
                body["system"] = SYSTEM.into();
            }
            wire::messages_endpoint(base)
        }
    };
    Some(Request {
        provider,
        url: Url::parse(&endpoint).ok()?,
        auth,
        body: Some(body),
        chat,
    })
}

pub(super) async fn send(input: Request, output: &Mutex<Snapshot>) -> Result<()> {
    let Request {
        provider,
        url,
        auth,
        body,
        chat,
    } = input;
    let mut builder = Client::builder()
        .redirect(redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(if chat { 180 } else { 30 }));
    if url.host_str() == Some("localhost") {
        // Do not resolve a plaintext local service through external DNS.
        builder = builder.resolve_to_addrs(
            "localhost",
            &[
                ([127, 0, 0, 1], 0).into(),
                (std::net::Ipv6Addr::LOCALHOST, 0).into(),
            ],
        );
    }
    let client = builder.build().map_err(|_| "无法初始化模型连接。")?;
    let listing = body.is_none();
    let mut request = match body {
        Some(body) => client.post(url).json(&body),
        None => client.get(url),
    };
    if provider == Provider::Anthropic {
        request = request.header("anthropic-version", "2023-06-01");
        if let Some(key) = auth {
            request = request.header("x-api-key", key);
        }
    } else if let Some(key) = auth {
        request = request.header(AUTHORIZATION, key);
    }
    // Neither reqwest errors (which can include the URL) nor service error
    // bodies may cross the native bridge.
    let response = request.send().await.map_err(|err| {
        if err.is_timeout() {
            "连接超时，请重试。"
        } else {
            "无法连接模型服务，请检查服务地址和网络。"
        }
    })?;
    match response.status().as_u16() {
        200..=299 => (),
        300..=399 => return Err("不跟随重定向，请填写最终服务地址。"),
        401 | 403 => return Err("认证失败，请检查 API Key 和模型权限。"),
        429 => return Err("请求过于频繁或配额不足，请稍后再试。"),
        _ => return Err("模型请求失败，请检查服务地址、协议和模型。"),
    }
    let json_response = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("application/json")
        });
    if chat && !json_response {
        return stream(provider, response, output).await;
    }
    let value = read_json(response).await?;
    if !value["error"].is_null()
        || matches!(value["status"].as_str(), Some("failed" | "incomplete"))
    {
        return Err(BAD_REPLY);
    }
    if listing {
        let mut seen = HashSet::new();
        let models: Vec<_> = wire::parse_model_ids(&value)
            .into_iter()
            .filter(|id| model_id(id) && seen.insert(id.clone()))
            .take(512)
            .collect();
        if models.is_empty() {
            return Err("服务未返回模型列表，请手动填写模型。");
        }
        output.lock().unwrap().models = models;
    } else {
        let text = match provider {
            Provider::Openai => wire::parse_openai_chat_message_content(&value),
            Provider::OpenaiResponses => wire::parse_openai_response_text(&value),
            Provider::Anthropic => wire::parse_anthropic_message_text(&value),
        };
        if text.is_empty() {
            return Err(BAD_REPLY);
        }
        if text.len() > MAX_TEXT {
            return Err(TOO_LONG);
        }
        if chat {
            output.lock().unwrap().text = text;
        }
    }
    Ok(())
}

async fn read_json(mut response: Response) -> Result<Value> {
    let mut data = vec![];
    while let Some(chunk) = response.chunk().await.map_err(|_| INTERRUPTED)? {
        if data.len() + chunk.len() > MAX_BODY {
            return Err(TOO_LONG);
        }
        data.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&data).map_err(|_| BAD_REPLY)
}

async fn stream(
    provider: Provider,
    mut response: Response,
    output: &Mutex<Snapshot>,
) -> Result<()> {
    let mut total = 0;
    let mut frame = Vec::new();
    // Keep bytes until an SSE record boundary, not until a transport chunk
    // ends: a UTF-8 character and even the CRLF pair may straddle two chunks.
    while let Some(chunk) = response.chunk().await.map_err(|_| INTERRUPTED)? {
        total += chunk.len();
        if total > MAX_BODY {
            return Err(TOO_LONG);
        }
        for &byte in chunk.iter() {
            if frame.len() >= MAX_FRAME {
                return Err(TOO_LONG);
            }
            frame.push(byte);
            if byte == b'\n' && (frame.ends_with(b"\n\n") || frame.ends_with(b"\n\r\n")) {
                let source = std::str::from_utf8(&frame).map_err(|_| BAD_REPLY)?;
                if let Some(event) = wire::parse_sse_event(source)
                    && process_event(provider, event, output)?
                {
                    return if output.lock().unwrap().text.trim().is_empty() {
                        Err(BAD_REPLY)
                    } else {
                        Ok(())
                    };
                }
                frame.clear();
            }
        }
    }
    Err(INTERRUPTED)
}

fn process_event(
    provider: Provider,
    mut event: wire::SseEvent,
    output: &Mutex<Snapshot>,
) -> Result<bool> {
    if provider == Provider::Openai && event.data.trim() == "[DONE]" {
        return Ok(true);
    }
    let value: Value = serde_json::from_str(&event.data).map_err(|_| BAD_REPLY)?;
    let kind = wire::event_type(&value, &event);
    if !value["error"].is_null()
        || event.event == "error"
        || matches!(kind, "error" | "response.failed" | "response.incomplete")
    {
        return Err(INTERRUPTED);
    }
    let (delta, complete) = match provider {
        Provider::Openai => {
            let reason = value["choices"][0]["finish_reason"].as_str();
            if reason.is_some_and(|reason| !reason.is_empty() && reason != "stop") {
                return Err(INTERRUPTED);
            }
            (
                wire::parse_openai_chat_delta(&event.data),
                reason == Some("stop"),
            )
        }
        Provider::OpenaiResponses => (
            wire::parse_openai_response_text_delta(&event),
            kind == "response.completed",
        ),
        Provider::Anthropic => {
            if kind == "message_stop" {
                return Ok(true);
            }
            if kind == "message_delta"
                && matches!(
                    value["delta"]["stop_reason"].as_str(),
                    Some("max_tokens" | "tool_use")
                )
            {
                return Err(INTERRUPTED);
            }
            event.event = kind.to_owned();
            (wire::parse_anthropic_text_delta(&event), false)
        }
    };
    if let Some(text) = delta {
        let mut state = output.lock().unwrap();
        if state.text.len() + text.len() > MAX_TEXT {
            return Err(TOO_LONG);
        }
        state.text.push_str(&text);
    }
    Ok(complete)
}
