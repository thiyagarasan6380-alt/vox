//! Gemini and OpenAI. Only the words of a command are sent, never audio or files.
//! The model picks from the same fixed list as the local one.
use super::{schema, INSTRUCTIONS};
use crate::security::{self, Provider};
use serde_json::{json, Value};
use std::time::Duration;

const GEMINI: &str = "https://generativelanguage.googleapis.com";
const OPENAI: &str = "https://api.openai.com";

fn name(provider: Provider) -> &'static str {
    match provider {
        Provider::Gemini => "Gemini",
        Provider::OpenAi => "OpenAI",
    }
}

/// The model's JSON answer to one command.
pub(super) async fn ask(
    provider: Provider,
    model: &str,
    text: &str,
    sent: &mut bool,
) -> Result<String, String> {
    let key = security::get_key(provider)?
        .ok_or_else(|| format!("Add your {} key in Settings first.", name(provider)))?;
    let base = match provider {
        Provider::Gemini => GEMINI,
        Provider::OpenAi => OPENAI,
    };
    // Set before sending: a failed request may still have delivered the words.
    *sent = true;
    send(provider, base, &key, model, text).await
}

fn request(provider: Provider, model: &str, text: &str) -> (String, Value) {
    match provider {
        Provider::Gemini => (
            format!("/v1beta/models/{model}:generateContent"),
            json!({
                "systemInstruction": { "parts": [{ "text": INSTRUCTIONS }] },
                "contents": [{ "role": "user", "parts": [{ "text": text }] }],
                "generationConfig": {
                    "responseFormat": {
                        "text": { "mimeType": "APPLICATION_JSON", "schema": schema() }
                    }
                }
            }),
        ),
        Provider::OpenAi => (
            "/v1/chat/completions".into(),
            json!({
                "model": model,
                // Do not keep the request in the account's stored completions.
                "store": false,
                "messages": [
                    { "role": "system", "content": INSTRUCTIONS },
                    { "role": "user", "content": text }
                ],
                "response_format": {
                    "type": "json_schema",
                    "json_schema": { "name": "command", "strict": true, "schema": schema() }
                }
            }),
        ),
    }
}

fn content(provider: Provider, reply: &Value) -> Option<String> {
    match provider {
        Provider::Gemini => reply["candidates"][0]["content"]["parts"]
            .as_array()?
            .iter()
            // Thinking summaries are not the answer.
            .filter(|p| p["thought"].as_bool() != Some(true))
            .find_map(|p| p["text"].as_str())
            .map(String::from),
        Provider::OpenAi => reply["choices"][0]["message"]["content"]
            .as_str()
            .map(String::from),
    }
}

async fn send(
    provider: Provider,
    base: &str,
    key: &str,
    model: &str,
    text: &str,
) -> Result<String, String> {
    let who = name(provider);
    let (path, body) = request(provider, model, text);
    let client = reqwest::Client::builder()
        // A redirect must never carry the key or the words somewhere else.
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let builder = client
        .post(format!("{base}{path}"))
        .header("Content-Type", "application/json");
    let builder = match provider {
        Provider::Gemini => builder.header("x-goog-api-key", key),
        Provider::OpenAi => builder.header("Authorization", format!("Bearer {key}")),
    };
    let offline = |_| format!("Could not reach {who}. Check your internet connection.");
    let response = builder
        .body(body.to_string())
        .send()
        .await
        .map_err(offline)?;
    let status = response.status();
    let bytes = response.bytes().await.map_err(offline)?;
    let reply: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(match status.as_u16() {
            401 | 403 => format!("{who} rejected the key. Check it in Settings."),
            404 => format!("{who} has no model called {model}."),
            429 => format!("{who} says your usage limit is reached. Try again later."),
            code => {
                let detail: String = reply["error"]["message"]
                    .as_str()
                    .unwrap_or("no details")
                    .chars()
                    .take(160)
                    .collect();
                format!("{who} reported error {code}: {detail}")
            }
        });
    }
    content(provider, &reply).ok_or_else(|| format!("{who} sent an answer VOX could not read."))
}
