//! A question in, a stream of text out. At most one earlier exchange goes with it.

use std::io::{BufRead, BufReader};
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde_json::{Value, json};

pub const SYSTEM_PROMPT: &str = "\
You are a quick-reference tool in a programmer's terminal. The user is in the \
middle of coding and wants to glance at the answer and get straight back to \
work, instead of searching the web.

- Lead with the answer: the command, snippet or fact. No greeting, no restating \
the question, no summary or offer of more help at the end.
- Keep it short: usually one code block plus at most two or three short lines, \
under 15 lines in total. Go longer only if the question asks for detail.
- Show the one idiomatic way. Mention an alternative or a pitfall only if it is \
likely to bite them.
- Make code minimal and ready to copy, in fenced blocks with a language tag. \
Comment only what is not obvious.
- The user can send at most one follow-up, so do not spend a turn asking for \
clarification. Pick the most likely meaning and name that assumption in a few \
words. When answering a follow-up, give only what is new or changed.
- If you are unsure, or the answer depends on a version, say so in one line.
- The terminal renders only code blocks, inline code, bold and headings, so do \
not use tables or links.";

#[derive(Clone, Copy, PartialEq)]
pub enum Provider {
    Anthropic,
    OpenAi,
    DeepSeek,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Anthropic, Provider::OpenAi, Provider::DeepSeek];

    fn key_name(self) -> &'static str {
        match self {
            Provider::Anthropic => "ANTHROPIC_API_KEY",
            Provider::OpenAi => "OPENAI_API_KEY",
            Provider::DeepSeek => "DEEPSEEK_API_KEY",
        }
    }

    fn key(self) -> Option<String> {
        std::env::var(self.key_name())
            .ok()
            .filter(|k| !k.is_empty())
    }
}

/// Whether a provider can be used right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    Checking,
    Connected,
    NoKey,
    Rejected,
    Offline,
    Failed,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Checking => "wait…",
            Status::Connected => "connected",
            Status::NoKey => "no key",
            Status::Rejected => "bad key",
            Status::Offline => "offline",
            Status::Failed => "error",
        }
    }
}

/// Lists the provider's models, which is free, to see if the key works.
pub fn check(provider: Provider) -> Status {
    let Some(key) = provider.key() else {
        return Status::NoKey;
    };
    let agent = agent(Duration::from_secs(10));
    let request = match provider {
        Provider::Anthropic => agent
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", &key)
            .header("anthropic-version", "2026-10-21"),
        Provider::OpenAi => agent
            .get("https://api.openai.com/v1/models")
            .header("authorization", &format!("Bearer {key}")),
        Provider::DeepSeek => agent
            .get("https://api.deepseek.com/models")
            .header("authorization", &format!("Bearer {key}")),
    };
    match request.call().map(|r| r.status().as_u16()) {
        Ok(200) => Status::Connected,
        Ok(401 | 403) => Status::Rejected,
        Ok(_) => Status::Failed,
        Err(_) => Status::Offline,
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false) // we want the error body
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(timeout))
        .build()
        .into()
}

pub struct Model {
    pub provider: Provider,
    pub id: &'static str,
}

/// Edit this list to add or remove models. The first one is the default.
pub const MODELS: &[Model] = &[
    Model {
        provider: Provider::Anthropic,
        id: "claude-opus-5-5",
    },
    Model {
        provider: Provider::Anthropic,
        id: "claude-sonnet-5-5",
    },
    Model {
        provider: Provider::OpenAi,
        id: "gpt-6.2-astra",
    },
    Model {
        provider: Provider::OpenAi,
        id: "gpt-6.1-terra",
    },
    Model {
        provider: Provider::DeepSeek,
        id: "deepseek-v4-pro",
    },
    Model {
        provider: Provider::DeepSeek,
        id: "deepseek-flash",
    },
];

#[derive(Debug, PartialEq)]
pub enum Event {
    Text(String),
    /// Something the user should know about the answer, e.g. it was cut off.
    Notice(String),
    Done,
    Error(String),
}

/// An answered question, sent along with its follow-up.
#[derive(Debug, Clone, PartialEq)]
pub struct Exchange {
    pub question: String,
    pub answer: String,
}

/// The conversation to send, without the system prompt.
fn messages(earlier: Option<&Exchange>, question: &str) -> Vec<Value> {
    let mut messages = vec![];
    if let Some(earlier) = earlier {
        messages.push(json!({"role": "user", "content": earlier.question}));
        messages.push(json!({"role": "assistant", "content": earlier.answer}));
    }
    messages.push(json!({"role": "user", "content": question}));
    messages
}

/// Streams the answer into `tx`. Stops quietly if the receiver is dropped.
pub fn ask(model: &Model, earlier: Option<Exchange>, question: &str, tx: Sender<Event>) {
    if let Err(message) = stream(model, messages(earlier.as_ref(), question), &tx) {
        let _ = tx.send(Event::Error(message));
    }
}

fn stream(model: &Model, mut messages: Vec<Value>, tx: &Sender<Event>) -> Result<(), String> {
    let url = match model.provider {
        Provider::Anthropic => "https://api.anthropic.com/v1/messages",
        Provider::OpenAi => "https://api.openai.com/v1/chat/completions",
        Provider::DeepSeek => "https://api.deepseek.com/chat/completions",
    };
    let key = model
        .provider
        .key()
        .ok_or_else(|| format!("{} is not set", model.provider.key_name()))?;

    let agent = agent(Duration::from_secs(600));

    let request = agent.post(url).header("content-type", "application/json");
    let (request, body) = match model.provider {
        Provider::Anthropic => (
            request
                .header("x-api-key", &key)
                .header("anthropic-version", "2026-10-21")
                // If a safety classifier declines, let the API retry on another model.
                .header("anthropic-beta", "server-side-fallback-2026-07-01"),
            json!({
                "model": model.id,
                "max_tokens": 64000,
                // Quick lookups: favour a fast reply over long thinking.
                "output_config": {"effort": "low"},
                "stream": true,
                "fallbacks": "default",
                "system": SYSTEM_PROMPT,
                "messages": messages,
            }),
        ),
        Provider::OpenAi | Provider::DeepSeek => {
            messages.insert(0, json!({"role": "system", "content": SYSTEM_PROMPT}));
            (
                request.header("authorization", &format!("Bearer {key}")),
                json!({"model": model.id, "stream": true, "messages": messages}),
            )
        }
    };

    let mut response = request.send(body.to_string()).map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        let body = response.body_mut().read_to_string().unwrap_or_default();
        let detail = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
            .unwrap_or(body);
        return Err(format!("HTTP {}: {detail}", status.as_u16()));
    }

    // Server-sent events: we only care about the "data:" lines.
    for line in BufReader::new(response.into_body().into_reader()).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        for event in parse(model.provider, data.trim()) {
            let last = matches!(event, Event::Done | Event::Error(_));
            if tx.send(event).is_err() || last {
                return Ok(());
            }
        }
    }
    Err("connection closed before the answer finished".into())
}

fn parse(provider: Provider, data: &str) -> Vec<Event> {
    if data == "[DONE]" {
        return vec![Event::Done];
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return vec![];
    };
    if let Some(message) = v["error"]["message"].as_str() {
        return vec![Event::Error(message.into())];
    }

    let mut events = vec![];
    if provider == Provider::Anthropic {
        match v["type"].as_str() {
            Some("content_block_delta") if v["delta"]["type"] == "text_delta" => {
                if let Some(text) = v["delta"]["text"].as_str() {
                    events.push(Event::Text(text.into()));
                }
            }
            Some("message_delta") => match v["delta"]["stop_reason"].as_str() {
                Some("refusal") => {
                    events.push(Event::Notice("the model declined to answer".into()))
                }
                Some("max_tokens") => events.push(Event::Notice("answer cut off (length)".into())),
                _ => {}
            },
            Some("message_stop") => events.push(Event::Done),
            _ => {}
        }
    } else {
        let choice = &v["choices"][0];
        if let Some(text) = choice["delta"]["content"]
            .as_str()
            .filter(|t| !t.is_empty())
        {
            events.push(Event::Text(text.into()));
        }
        match choice["finish_reason"].as_str() {
            Some("length") => events.push(Event::Notice("answer cut off (length)".into())),
            Some("content_filter") => events.push(Event::Notice("answer was filtered".into())),
            _ => {}
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_up_carries_the_earlier_exchange() {
        let earlier = Exchange {
            question: "q1".into(),
            answer: "a1".into(),
        };
        let sent = messages(Some(&earlier), "q2");
        let roles: Vec<_> = sent.iter().map(|m| m["role"].as_str()).collect();
        assert_eq!(roles, [Some("user"), Some("assistant"), Some("user")]);
        assert_eq!(sent[2]["content"], "q2");
        assert_eq!(messages(None, "q").len(), 1);
    }

    #[test]
    fn parses_anthropic_events() {
        let delta = r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"hi"}}"#;
        assert_eq!(
            parse(Provider::Anthropic, delta),
            [Event::Text("hi".into())]
        );
        let thinking =
            r#"{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"x"}}"#;
        assert!(parse(Provider::Anthropic, thinking).is_empty());
        assert_eq!(
            parse(Provider::Anthropic, r#"{"type":"message_stop"}"#),
            [Event::Done]
        );
        let error = r#"{"type":"error","error":{"message":"Overloaded"}}"#;
        assert_eq!(
            parse(Provider::Anthropic, error),
            [Event::Error("Overloaded".into())]
        );
    }

    #[test]
    fn parses_openai_style_events() {
        let delta = r#"{"choices":[{"delta":{"content":"hi"},"finish_reason":null}]}"#;
        assert_eq!(parse(Provider::OpenAi, delta), [Event::Text("hi".into())]);
        // DeepSeek sends reasoning with a null content; it is not shown.
        let reasoning = r#"{"choices":[{"delta":{"content":null,"reasoning_content":"x"}}]}"#;
        assert!(parse(Provider::DeepSeek, reasoning).is_empty());
        assert_eq!(parse(Provider::DeepSeek, "[DONE]"), [Event::Done]);
    }
}
