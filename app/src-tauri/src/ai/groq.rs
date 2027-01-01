//! Chat completions as documented on 2027-01-01: https://console.groq.com/docs/api-reference,
//! https://console.groq.com/docs/structured-outputs, https://console.groq.com/docs/reasoning

use serde_json::json;

use super::{Refusal, Reply, Request, post};

pub fn ask(base: &str, r: &Request) -> Result<Reply, Refusal> {
    let body = json!({
        "model": r.model.id,
        "messages": [{ "role": "system", "content": r.system }, { "role": "user", "content": r.message }],
        "max_completion_tokens": r.model.max_output,
        "reasoning_effort": "medium",
        "include_reasoning": false,
        "response_format": { "type": "json_schema", "json_schema": { "name": "answer", "strict": true, "schema": r.schema } },
    });
    let answer = post(&format!("{base}/openai/v1/chat/completions"), &[("Authorization", &format!("Bearer {}", r.key))], &body)?;
    let tokens = |name: &str| answer["usage"][name].as_u64().unwrap_or(0);
    let text = answer["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string();
    Ok(Reply { text, input: tokens("prompt_tokens"), output: tokens("completion_tokens") })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{model, request, serve};
    use super::*;

    #[test]
    fn sends_the_documented_request_and_reads_the_answer() {
        let reply = json!({
            "choices": [{ "index": 0, "message": { "role": "assistant", "content": "{}" }, "finish_reason": "stop" }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 7, "total_tokens": 17 },
        });
        let (base, server) = serve("200 OK", reply.to_string());
        let (model, schema) = (model(), json!({ "type": "object" }));
        assert_eq!(ask(&base, &request(&model, &schema)), Ok(Reply { text: "{}".into(), input: 10, output: 7 }));
        let (head, body) = server.join().unwrap();
        assert!(head.starts_with("post /openai/v1/chat/completions ") && head.contains("authorization: bearer test-key"));
        assert_eq!((&body["model"], &body["max_completion_tokens"], &body["messages"][1]["content"]), (&json!("a-model"), &json!(100), &json!("the message")));
        assert_eq!((&body["response_format"]["json_schema"]["strict"], &body["response_format"]["json_schema"]["schema"]), (&json!(true), &schema));
    }
}
