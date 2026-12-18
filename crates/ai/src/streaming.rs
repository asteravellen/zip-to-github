//! Unified Server-Sent Events (SSE) parser for AI provider streaming (Module 35).

/// Extracts the JSON payload from a single SSE `data:` line.
/// Returns `None` for comments/empty lines and `Some("[DONE]")` for stream terminators.
pub fn parse_sse_data_line(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(':') {
        return None;
    }
    trimmed.strip_prefix("data:").map(|s| s.trim())
}

/// Extracts text delta from an OpenAI-compatible SSE JSON chunk.
pub fn extract_openai_delta(json_payload: &str) -> Option<String> {
    if json_payload == "[DONE]" {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(json_payload).ok()?;
    val["choices"][0]["delta"]["content"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Extracts text delta from an Anthropic `content_block_delta` SSE JSON chunk.
pub fn extract_anthropic_delta(json_payload: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(json_payload).ok()?;
    if val["type"].as_str() == Some("content_block_delta") {
        return val["delta"]["text"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
    }
    None
}

/// Extracts text delta from a Gemini `streamGenerateContent` JSON chunk.
pub fn extract_gemini_delta(json_payload: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(json_payload).ok()?;
    val["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sse_lines_and_provider_deltas() {
        assert_eq!(parse_sse_data_line(": keep-alive"), None);
        assert_eq!(parse_sse_data_line("data: [DONE]"), Some("[DONE]"));

        let oai = r#"{"choices":[{"delta":{"content":"Hello"}}]}"#;
        assert_eq!(extract_openai_delta(oai).as_deref(), Some("Hello"));

        let ant = r#"{"type":"content_block_delta","delta":{"text":"World"}}"#;
        assert_eq!(extract_anthropic_delta(ant).as_deref(), Some("World"));

        let gem = r#"{"candidates":[{"content":{"parts":[{"text":"!"}]}}]}"#;
        assert_eq!(extract_gemini_delta(gem).as_deref(), Some("!"));
    }
}
