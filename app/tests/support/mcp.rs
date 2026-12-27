//! Asks the server at `/mcp`, as an assistant's program would.

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

pub async fn send(app: &Application, secret: &str, method: &str, params: Value) -> TestResponse {
    app.post("/mcp")
        .token(secret)
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
        .header("accept", "application/json, text/event-stream")
        .await
}

/// The result of a tool that ran, whether or not it found something.
pub async fn call(app: &Application, secret: &str, tool: &str, arguments: Value) -> Value {
    let response = send(
        app,
        secret,
        "tools/call",
        json!({ "name": tool, "arguments": arguments }),
    )
    .await;
    response.assert_ok();
    let answer: Value = response.json();
    assert!(answer["result"].is_object(), "{tool}: {answer}");
    answer["result"].clone()
}

/// Every tool as the server describes it.
pub async fn tools(app: &Application, secret: &str) -> Vec<Value> {
    let response = send(app, secret, "tools/list", json!({})).await;
    response.assert_ok();
    response.json()["result"]["tools"].as_array().expect("a list").clone()
}
