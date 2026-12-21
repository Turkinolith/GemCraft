use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn stdio_session_previews_commits_and_reopens_without_overwriting() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let workspace = std::env::temp_dir().join(format!("gemcraft-mcp-{nonce}"));
    fs::create_dir(&workspace).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_gemcraft-mcp"))
        .arg("--workspace")
        .arg(&workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let exchange =
        |input: &mut std::process::ChildStdin, output: &mut BufReader<_>, request: Value| {
            writeln!(input, "{request}").unwrap();
            let mut line = String::new();
            output.read_line(&mut line).unwrap();
            let reply: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(reply["id"], request["id"]);
            reply["result"].clone()
        };
    let init = exchange(
        &mut input,
        &mut output,
        json!({
            "jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":"GemCraft test","version":"1"}
            }
        }),
    );
    assert_eq!(init["protocolVersion"], "2025-11-25");
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    let list = exchange(
        &mut input,
        &mut output,
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    );
    assert!(
        list["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "catalog_search")
    );
    let mut call = |name: &str, arguments: Value| {
        exchange(
            &mut input,
            &mut output,
            json!({
                "jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":arguments}
            }),
        )
    };
    let cut = json!({"side":"Pavilion","angle_degrees":45.0,"depth_mm":4.0,"tooth":96,"gear":96,"symmetry":4});
    assert!(
        call("design_preview_cut", cut.clone())["structuredContent"]["removed_mm3"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    assert_eq!(
        call("design_inspect", json!({}))["structuredContent"]["face_count"],
        6
    );
    let edited = call("design_commit_cut", cut)["structuredContent"].clone();
    assert_eq!(edited["tiers"].as_array().unwrap().len(), 1);
    assert_eq!(
        call("design_undo", json!({}))["structuredContent"]["face_count"],
        6
    );
    assert_eq!(
        call("design_redo", json!({}))["structuredContent"]["face_count"],
        edited["face_count"]
    );
    let filename = json!({"path":"agent.gemcraft"});
    assert_eq!(call("design_save", filename.clone())["isError"], false);
    assert_eq!(call("design_save", filename.clone())["isError"], true);
    assert_eq!(
        call("design_new", json!({}))["structuredContent"]["face_count"],
        6
    );
    assert_eq!(
        call("design_open", filename)["structuredContent"]["face_count"],
        edited["face_count"]
    );
    drop(input);
    assert!(child.wait().unwrap().success());
    fs::remove_file(workspace.join("agent.gemcraft")).unwrap();
    fs::remove_dir(workspace).unwrap();
}
