use reqwest::Client;
use serde::{Deserialize, Serialize};

const KEYRING_SERVICE: &str = "gnamail.ai";
const KEYRING_KEY_API_KEY: &str = "api_key";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub base_url: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChatMessage {
    role: String,
    content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OllamaChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    stream: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OpenAiChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
}

/// Save an optional AI API key in the OS keyring (`gnamail.ai`). Never plaintext in SQLite.
pub fn save_ai_api_key(api_key: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_KEY_API_KEY)
        .map_err(|e| format!("Keyring error: {}", e))?;
    if api_key.trim().is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(api_key.trim())
        .map_err(|e| format!("Failed to save AI API key in keyring: {}", e))
}

/// Load the optional AI API key from the OS keyring.
pub fn load_ai_api_key() -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_KEY_API_KEY).ok()?;
    entry.get_password().ok().filter(|s| !s.trim().is_empty())
}

fn is_ollama_url(base_url: &str) -> bool {
    let lower = base_url.to_ascii_lowercase();
    lower.contains("11434") || lower.contains("/api/chat")
}

/// Build either an Ollama `/api/chat` or OpenAI-compatible `/v1/chat/completions` endpoint and JSON body.
pub fn build_chat_request(
    base_url: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> (String, serde_json::Value) {
    let trimmed = base_url.trim_end_matches('/');
    let messages = vec![
        ChatMessage {
            role: "system".into(),
            content: system_prompt.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: user_prompt.into(),
        },
    ];
    if is_ollama_url(trimmed) {
        let url = if trimmed.ends_with("/api/chat") {
            trimmed.to_string()
        } else {
            format!("{}/api/chat", trimmed)
        };
        let body = serde_json::to_value(OllamaChatRequest {
            model: model.to_string(),
            messages,
            stream: false,
        })
        .unwrap_or_default();
        (url, body)
    } else {
        let url = if trimmed.ends_with("/chat/completions") {
            trimmed.to_string()
        } else if trimmed.ends_with("/v1") {
            format!("{}/chat/completions", trimmed)
        } else {
            format!("{}/v1/chat/completions", trimmed)
        };
        let body = serde_json::to_value(OpenAiChatRequest {
            model: model.to_string(),
            messages,
            temperature: 0.3,
        })
        .unwrap_or_default();
        (url, body)
    }
}

/// Send a chat completion request to a configured Ollama or OpenAI-compatible endpoint.
pub async fn chat_complete(
    config: &AiConfig,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, String> {
    if config.base_url.trim().is_empty() || config.model.trim().is_empty() {
        return Err("AI base URL and model name are required.".into());
    }
    let (url, body) = build_chat_request(&config.base_url, &config.model, system_prompt, user_prompt);
    let client = Client::new();
    let mut req = client.post(&url).json(&body);
    if let Some(key) = load_ai_api_key() {
        req = req.bearer_auth(key);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("AI request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("AI endpoint returned HTTP {}", resp.status()));
    }
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid AI response JSON: {}", e))?;

    // Ollama format: { message: { content: "..." } }
    if let Some(text) = json
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
    {
        return Ok(text.trim().to_string());
    }
    // OpenAI format: { choices: [{ message: { content: "..." } }] }
    if let Some(text) = json
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|first| first.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
    {
        return Ok(text.trim().to_string());
    }
    Err("Unrecognized AI response format.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_ollama_and_openai_payloads() {
        let (ollama_url, ollama_body) = build_chat_request(
            "http://localhost:11434",
            "llama3.2",
            "Be concise.",
            "Summarize this.",
        );
        assert_eq!(ollama_url, "http://localhost:11434/api/chat");
        assert_eq!(ollama_body["stream"], false);
        assert_eq!(ollama_body["model"], "llama3.2");

        let (oai_url, oai_body) = build_chat_request(
            "https://api.example.com",
            "gpt-4o-mini",
            "Be helpful.",
            "Draft a reply.",
        );
        assert_eq!(oai_url, "https://api.example.com/v1/chat/completions");
        assert_eq!(oai_body["messages"].as_array().unwrap().len(), 2);
    }
}
