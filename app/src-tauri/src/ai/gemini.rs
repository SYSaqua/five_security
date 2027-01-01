//! Interactions API as documented on 2027-01-01: https://ai.google.dev/api/interactions-api,
//! https://aistudio.google.com/docs/structured-output

use serde_json::{Value, json};

use super::{Refusal, Reply, Request, post};

pub fn ask(base: &str, r: &Request) -> Result<Reply, Refusal> {
    let body = json!({
        "model": r.model.id,
        // The default would keep the code for up to 55 days.
        "store": false,
        "system_instruction": r.system,
        "input": r.message,
        "generation_config": { "thinking_level": "medium", "max_output_tokens": r.model.max_output },
        "response_format": { "type": "text", "mime_type": "application/json", "schema": r.schema },
    });
    let answer = post(&format!("{base}/v1beta/interactions"), &[("x-goog-api-key", r.key), ("Api-Revision", "2026-05-20")], &body)?;
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let text = list(&answer["steps"])
        .iter()
        .filter(|s| s["type"] == "model_output")
        .flat_map(|s| list(&s["content"]))
        .filter(|c| c["type"] == "text")
        .filter_map(|c| c["text"].as_str().map(String::from))
        .collect();
    let tokens = |name: &str| answer["usage"][name].as_u64().unwrap_or(0);
    Ok(Reply { text, input: tokens("total_input_tokens"), output: tokens("total_output_tokens") + tokens("total_thought_tokens") })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{model, request, serve};
    use super::*;

    #[test]
    fn sends_the_documented_request_and_reads_the_answer() {
        let reply = json!({
            "status": "completed",
            "steps": [{ "type": "thought", "signature": "x" }, { "type": "model_output", "content": [{ "type": "text", "text": "{}" }] }],
            "usage": { "total_input_tokens": 10, "total_output_tokens": 3, "total_thought_tokens": 4 },
        });
        let (base, server) = serve("200 OK", reply.to_string());
        let (model, schema) = (model(), json!({ "type": "object" }));
        assert_eq!(ask(&base, &request(&model, &schema)), Ok(Reply { text: "{}".into(), input: 10, output: 7 }));
        let (head, body) = server.join().unwrap();
        assert!(head.starts_with("post /v1beta/interactions ") && head.contains("x-goog-api-key: test-key") && head.contains("api-revision: 2026-05-20"));
        assert_eq!((&body["model"], &body["store"], &body["input"]), (&json!("a-model"), &json!(false), &json!("the message")));
        assert_eq!((&body["system_instruction"], &body["response_format"]["schema"]), (&json!("the rules"), &schema));
    }
}
