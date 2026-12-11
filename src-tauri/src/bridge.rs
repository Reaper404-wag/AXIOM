use super::*;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[tauri::command]
pub async fn mcp(
    state: State<'_, Engine>,
    path: String,
    program: String,
    args: Vec<String>,
    name: String,
    arguments: Value,
) -> Res<Value> {
    state.memory(&path)?;
    if !Path::new(&program).is_absolute()
        || !Path::new(&program).is_file()
        || args.len() > 50
        || !arguments.is_object()
    {
        return Err("Use an absolute executable path and JSON object".into());
    }
    let (_lock, stop) = state.acquire("mcp")?;
    exchange(path, program, args, name, arguments, stop).await
}

async fn exchange(
    path: String,
    program: String,
    args: Vec<String>,
    name: String,
    arguments: Value,
    mut stop: watch::Receiver<bool>,
) -> Res<Value> {
    let mut c = std::process::Command::new(program);
    ws::hide(&mut c);
    let mut child = tokio::process::Command::from(c)
        .args(args)
        .current_dir(path)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("GEMINI_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .stdout(Stdio::piped())
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(err)?;
    let mut writer = child.stdin.take().unwrap();
    let mut input = BufReader::new(child.stdout.take().unwrap()).lines();
    let action = async {
        let mut packet = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"AXIOM","version":env!("CARGO_PKG_VERSION")}}});
        for id in [1, 2] {
            writer
                .write_all(format!("{packet}\n").as_bytes())
                .await
                .map_err(err)?;
            loop {
                let line = input
                    .next_line()
                    .await
                    .map_err(err)?
                    .ok_or("MCP server disconnected")?;
                if line.len() > 1_000_000 {
                    return Err("MCP message >1MB".into());
                }
                let m: Value = serde_json::from_str(&line).map_err(err)?;
                if m.get("method").is_some() {
                    if let Some(key) = m.get("id") {
                        let response = if m["method"] == "ping" {
                            json!({"jsonrpc":"2.0","id":key,"result":{}})
                        } else {
                            json!({"jsonrpc":"2.0","id":key,"error":{"code":-32601,"message":"Unsupported"}})
                        };
                        writer
                            .write_all(format!("{response}\n").as_bytes())
                            .await
                            .map_err(err)?;
                    }
                    continue;
                }
                if m["id"] != id {
                    continue;
                }
                if m.get("error").is_some() {
                    return Err(m["error"].to_string());
                }
                if id == 2 {
                    return Ok(m["result"].clone());
                }
                if !matches!(
                    m["result"]["protocolVersion"].as_str(),
                    Some("2025-06-18" | "2025-03-26" | "2024-11-05")
                ) {
                    return Err("Unsupported MCP version".into());
                }
                writer
                    .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
                    .await
                    .map_err(err)?;
                packet = if name.is_empty() {
                    json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}})
                } else {
                    json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":arguments}})
                };
                break;
            }
        }
        Err("MCP response missing".into())
    };
    tokio::select! {_ = stop.changed()=>Err("Stopped".into()), r=tokio::time::timeout(std::time::Duration::from_secs(60),action)=>r.map_err(|_|"MCP timeout")?}
}

#[tokio::test]
async fn stdio_lists_and_calls_tools() {
    let mock = r#"
import json
def send(i, data):
    print(json.dumps(dict(jsonrpc="2.0",id=i,result=data)),flush=True)
assert json.loads(input())["method"] == "initialize"
send(1,dict(protocolVersion="2025-06-18",capabilities={"tools":{}}))
assert json.loads(input())["method"] == "notifications/initialized"
req=json.loads(input())
if req["method"]=="tools/list":
    send(2,dict(tools=[dict(name="echo")]))
else:
    assert req["method"]=="tools/call" and req["params"]["name"]=="echo"
    send(2,dict(content=[dict(type="text",text=req["params"]["arguments"]["msg"])]))
"#;
    let (_tx, rx) = watch::channel(false);
    let send = |name: &str| {
        exchange(
            ".".into(),
            "python".into(),
            vec!["-c".into(), mock.into()],
            name.into(),
            json!({"msg":"ok"}),
            rx.clone(),
        )
    };
    assert_eq!(send("").await.unwrap()["tools"][0]["name"], "echo");
    assert_eq!(send("echo").await.unwrap()["content"][0]["text"], "ok");
}
