//! Gemini and OpenAI. Only the words of a command are sent, never audio or files.
//! The model picks from the same fixed list as the local one.
use super::{chat::messages, schema, INSTRUCTIONS};
use crate::security::{self, Provider};
use serde_json::{json, Value};
use std::time::Duration;

const GEMINI: &str = "https://generativelanguage.googleapis.com";
const OPENAI: &str = "https://api.openai.com";

fn name(provider: Provider) -> &'static str {
    match provider {
        Provider::Gemini => "Gemini",
        Provider::OpenAi => "OpenAI",
        Provider::Tavily => "Tavily",
    }
}

fn key_for(provider: Provider) -> Result<String, String> {
    security::get_key(provider)?
        .ok_or_else(|| format!("Add your {} key in Settings first.", name(provider)))
}

fn base(provider: Provider) -> &'static str {
    match provider {
        Provider::Gemini => GEMINI,
        Provider::OpenAi => OPENAI,
        // Search only; see `search`.
        Provider::Tavily => "",
    }
}

/// The model's JSON answer to one command.
pub(super) async fn ask(
    provider: Provider,
    model: &str,
    text: &str,
    sent: &mut bool,
) -> Result<String, String> {
    let key = key_for(provider)?;
    let request = request(provider, model, INSTRUCTIONS, &[], text, Some(schema()));
    // Set before sending: a failed request may still have delivered the words.
    *sent = true;
    send(provider, base(provider), &key, model, request).await
}

/// A spoken-style answer, with the recent turns for context.
pub(super) async fn chat(
    provider: Provider,
    model: &str,
    system: &str,
    past: &[(String, String)],
    text: &str,
    sent: &mut bool,
) -> Result<String, String> {
    let key = key_for(provider)?;
    let request = request(provider, model, system, past, text, None);
    *sent = true;
    send(provider, base(provider), &key, model, request).await
}

/// Answers a question about one JPEG picture, given as base64.
pub(super) async fn look(
    provider: Provider,
    model: &str,
    system: &str,
    question: &str,
    jpeg: &str,
    sent: &mut bool,
) -> Result<String, String> {
    let key = key_for(provider)?;
    let request = vision_request(provider, model, system, question, jpeg);
    *sent = true;
    send(provider, base(provider), &key, model, request).await
}

fn vision_request(
    provider: Provider,
    model: &str,
    system: &str,
    question: &str,
    jpeg: &str,
) -> (String, Value) {
    let (path, mut body) = request(provider, model, system, &[], question, None);
    // Add the picture beside the words of the only user turn.
    match provider {
        Provider::Gemini => {
            body["contents"][0]["parts"] = json!([
                { "text": question },
                { "inline_data": { "mime_type": "image/jpeg", "data": jpeg } }
            ]);
        }
        Provider::OpenAi => {
            body["messages"][1]["content"] = json!([
                { "type": "text", "text": question },
                { "type": "image_url",
                  "image_url": { "url": format!("data:image/jpeg;base64,{jpeg}") } }
            ]);
        }
        Provider::Tavily => {}
    }
    (path, body)
}

/// `shape` asks for JSON of that form; without it the answer is ordinary text.
fn request(
    provider: Provider,
    model: &str,
    system: &str,
    past: &[(String, String)],
    text: &str,
    shape: Option<Value>,
) -> (String, Value) {
    match provider {
        Provider::Gemini => {
            let turn =
                |role: &str, words: &str| json!({ "role": role, "parts": [{ "text": words }] });
            let mut contents = Vec::new();
            for (asked, answered) in past {
                contents.push(turn("user", asked));
                contents.push(turn("model", answered));
            }
            contents.push(turn("user", text));
            let mut body = json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": contents
            });
            if let Some(schema) = shape {
                body["generationConfig"] = json!({
                    "responseFormat": {
                        "text": { "mimeType": "APPLICATION_JSON", "schema": schema }
                    }
                });
            }
            (format!("/v1beta/models/{model}:generateContent"), body)
        }
        Provider::OpenAi => {
            let mut body = json!({
                "model": model,
                // Do not keep the request in the account's stored completions.
                "store": false,
                "messages": messages(system, past, text)
            });
            if let Some(schema) = shape {
                body["response_format"] = json!({
                    "type": "json_schema",
                    "json_schema": { "name": "command", "strict": true, "schema": schema }
                });
            }
            ("/v1/chat/completions".into(), body)
        }
        // Never a language model.
        Provider::Tavily => (String::new(), Value::Null),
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
        Provider::Tavily => None,
    }
}

async fn send(
    provider: Provider,
    base: &str,
    key: &str,
    model: &str,
    (path, body): (String, Value),
) -> Result<String, String> {
    let who = name(provider);
    let client = reqwest::Client::builder()
        // A redirect must never carry the key or the words somewhere else.
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())?;
    let builder = client
        .post(format!("{base}{path}"))
        .header("Content-Type", "application/json");
    let builder = match provider {
        Provider::Gemini => builder.header("x-goog-api-key", key),
        Provider::OpenAi | Provider::Tavily => {
            builder.header("Authorization", format!("Bearer {key}"))
        }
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
    content(provider, &reply).ok_or_else(|| format!("{who} sent an answer Neo could not read."))
}

#[cfg(test)]
mod vision_tests {
    use super::*;

    #[test]
    fn puts_the_picture_beside_the_question() {
        let (_, gemini) = vision_request(Provider::Gemini, "m", "s", "what is it", "/9j/x");
        assert_eq!(
            gemini["contents"][0]["parts"][1]["inline_data"]["data"],
            "/9j/x"
        );
        let (_, openai) = vision_request(Provider::OpenAi, "m", "s", "what is it", "/9j/x");
        assert_eq!(
            openai["messages"][1]["content"][1]["image_url"]["url"],
            "data:image/jpeg;base64,/9j/x"
        );
    }
}
