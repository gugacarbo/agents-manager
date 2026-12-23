use std::{env, fs, path::Path, process::Command};

use tauri::{
    WebviewWindowBuilder,
    ipc::{InvokeBody, InvokeResponseBody},
    test,
    webview::InvokeRequest,
};
use tempfile::tempdir;

use super::{test_specta_builder as specta_builder, with_ipc_handler};

const CHILD_HOME: &str = "AGENTS_MANAGER_IPC_SMOKE_HOME";

#[test]
fn list_agents_ipc_returns_agent_summaries() {
    if let Some(home) = env::var_os(CHILD_HOME) {
        assert_eq!(env::var_os("HOME").as_ref(), Some(&home));
        assert_list_agents_response(Path::new(&home));
        return;
    }

    let home = tempdir().expect("create temporary home");
    fs::create_dir(home.path().join(".claude")).expect("create Claude Code fixture");
    fs::write(
        home.path().join(".claude.json"),
        r#"{"mcpServers":{"github":{"command":"npx"},"docs":{"command":"uvx"}}}"#,
    )
    .expect("create Claude MCP fixture");
    fs::create_dir_all(home.path().join(".gemini/antigravity"))
        .expect("create Antigravity fixture");
    // Detection now requires >=1 usable managed file, not just the empty
    // anchor dir, so the fixture needs a real Antigravity config file.
    fs::create_dir_all(home.path().join(".gemini/config"))
        .expect("create Antigravity config fixture");
    fs::write(home.path().join(".gemini/config/config.json"), "{}")
        .expect("create Antigravity settings fixture");

    // BaseDirs reads HOME; set it only for this child, not for parallel tests.
    let output = Command::new(env::current_exe().expect("locate test executable"))
        .args([
            "--exact",
            "ipc_smoke::list_agents_ipc_returns_agent_summaries",
        ])
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join(".local/share"))
        .env(CHILD_HOME, home.path())
        .output()
        .expect("run IPC smoke test in an isolated home");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "IPC smoke child exited with {}\n{}\n{}",
        output.status,
        stdout,
        String::from_utf8_lossy(&output.stderr),
    );
}

fn assert_list_agents_response(home: &Path) {
    let app = with_ipc_handler(test::mock_builder(), &specta_builder())
        .build(tauri::generate_context!(
            test = true,
            assets = test::noop_assets()
        ))
        .expect("build app with MockRuntime");
    let window_config = app
        .config()
        .app
        .windows
        .iter()
        .find(|config| config.label == "main")
        .expect("configured main window");
    let webview = WebviewWindowBuilder::from_config(&app, window_config)
        .expect("configure MockRuntime window")
        .build()
        .expect("build MockRuntime window");
    let response = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "list_agents".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("get configured webview URL"),
            body: Default::default(),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("Tauri IPC must route list_agents successfully");
    let InvokeResponseBody::Json(json) = response else {
        panic!("expected a JSON IPC response, got {response:?}");
    };
    assert_tray_menu_is_limited(&app);
    assert_main_may_use_plugin_apis(&webview);
    let invalid_draft = tauri::utils::config::parse::parse_json_value(
        r#"{"draft":{"name":"test","connection":{"mode":"alias","alias":"-bad"}}}"#,
        Path::new("test_ssh_connection IPC"),
    )
    .expect("parse SSH request");
    let error = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "test_ssh_connection".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: InvokeBody::Json(invalid_draft),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect_err("invalid SSH destination must fail over IPC");
    assert_eq!(error["SshError"]["kind"], "invalid-input");
    // Read the wire keys and values independently of AgentSummary's serde rules.
    let payload =
        tauri::utils::config::parse::parse_json_value(&json, Path::new("list_agents IPC"))
            .expect("deserialize list_agents response JSON");
    let agents = payload.as_array().expect("array of agent summaries");
    assert_eq!(agents.len(), 3);
    for (kind, name, relative_path) in [
        // Claude evidence here is the lone ~/.claude.json (the ~/.claude
        // dir fixture is empty), so the detected path is that file; Antigravity
        // evidence lives under ~/.gemini/config.
        ("claude-code", "Claude Code", Some(".claude.json")),
        ("codex", "Codex", None),
        ("antigravity", "Antigravity", Some(".gemini/config")),
    ] {
        let agent = agents
            .iter()
            .find(|agent| agent["kind"] == kind)
            .unwrap_or_else(|| panic!("missing kind {kind} in {agents:?}"));
        assert_eq!(agent["name"], name);
        let detection = agent.get("detection").expect("missing detection wire key");
        if let Some(relative_path) = relative_path {
            assert_eq!(detection["status"], "detected");
            assert_eq!(
                detection["path"].as_str(),
                home.join(relative_path).to_str()
            );
        } else {
            assert_eq!(detection["status"], "missing", "{kind}: {detection}");
        }
    }

    let prefs_get = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "get_app_preferences".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: Default::default(),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("get_app_preferences must succeed over IPC");
    let InvokeResponseBody::Json(prefs_json) = prefs_get else {
        panic!("expected a JSON IPC response, got {prefs_get:?}");
    };
    let prefs_payload = tauri::utils::config::parse::parse_json_value(
        &prefs_json,
        Path::new("get_app_preferences IPC"),
    )
    .expect("deserialize get_app_preferences response JSON");
    assert_eq!(prefs_payload["minimizeToTray"], true);
    assert!(prefs_payload["trayShortcut"].is_null());
    assert_eq!(prefs_payload["launchOnStartup"], true);

    let update_prefs = tauri::utils::config::parse::parse_json_value(
        r#"{"preferences":{"minimizeToTray":false,"trayShortcut":"shift+ctrl+a","launchOnStartup":false}}"#,
        Path::new("set_app_preferences IPC"),
    )
    .expect("parse set_app_preferences request");
    let prefs_set = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "set_app_preferences".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: InvokeBody::Json(update_prefs),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("set_app_preferences must succeed over IPC");
    let InvokeResponseBody::Json(prefs_set_json) = prefs_set else {
        panic!("expected a JSON IPC response, got {prefs_set:?}");
    };
    let prefs_set_payload = tauri::utils::config::parse::parse_json_value(
        &prefs_set_json,
        Path::new("set_app_preferences IPC response"),
    )
    .expect("deserialize set_app_preferences response JSON");
    assert_eq!(prefs_set_payload["minimizeToTray"], false);
    assert_eq!(prefs_set_payload["trayShortcut"], "Ctrl+Shift+A");
    assert_eq!(prefs_set_payload["launchOnStartup"], false);

    assert_monitor_switch_is_announced(&app, &webview);

    let discover_resp = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "discover_library_import_candidates".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: Default::default(),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("discover_library_import_candidates must succeed over IPC");
    let InvokeResponseBody::Json(discover_json) = discover_resp else {
        panic!("expected a JSON IPC response, got {discover_resp:?}");
    };
    let candidates = tauri::utils::config::parse::parse_json_value(
        &discover_json,
        Path::new("discover_library_import_candidates IPC"),
    )
    .expect("deserialize discover_library_import_candidates response JSON");
    let candidate_list = candidates["candidates"]
        .as_array()
        .expect("array of import candidates");
    let docs_candidate = candidate_list
        .iter()
        .find(|item| item["category"] == "mcps" && item["mcpServerName"] == "docs")
        .expect("expected docs MCP candidate from .claude.json");
    assert_eq!(docs_candidate["sourceKind"], "global");
    assert_eq!(docs_candidate["conflictStatus"], "new");

    let import_body_str = format!(
        r#"{{"request":{{"items":[{{"candidateId":{cand_id},"category":"mcps","name":"docs","sourceKind":"global","sourcePath":{src_path},"projectId":null,"sshEnvId":null,"mcpServerName":"docs","conflictAction":"rename","confirmLiteralSecrets":null,"sourceSha256":{src_sha256}}},{{"candidateId":"missing-ssh","category":"mcps","name":"remote-mcp","sourceKind":"ssh","sourcePath":".claude.json","projectId":null,"sshEnvId":"disconnected-env","mcpServerName":"remote-mcp","conflictAction":"rename","confirmLiteralSecrets":null}}]}}}}"#,
        cand_id = docs_candidate["candidateId"],
        src_path = docs_candidate["sourcePath"],
        src_sha256 = docs_candidate["sourceSha256"],
    );
    let import_body = tauri::utils::config::parse::parse_json_value(
        &import_body_str,
        Path::new("import_to_library IPC"),
    )
    .expect("parse import_to_library request");
    let import_resp = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "import_to_library".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: InvokeBody::Json(import_body),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("import_to_library must succeed over IPC");
    let InvokeResponseBody::Json(import_json) = import_resp else {
        panic!("expected a JSON IPC response, got {import_resp:?}");
    };
    let import_payload = tauri::utils::config::parse::parse_json_value(
        &import_json,
        Path::new("import_to_library IPC response"),
    )
    .expect("deserialize import_to_library response JSON");
    assert_eq!(import_payload["importedCount"], 1);
    assert_eq!(import_payload["failedCount"], 1);
    assert_eq!(import_payload["skippedCount"], 0);
    assert_eq!(import_payload["overwrittenCount"], 0);
    let data_dir = crate::commands::data_dir().expect("resolve application data dir");
    assert!(data_dir.join("library/mcps/docs.json").is_file());
    assert!(!data_dir.join("library/sync-state.json").exists());

    let source_resp = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "get_library_source".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: Default::default(),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("get_library_source must succeed over IPC");
    let InvokeResponseBody::Json(source_json) = source_resp else {
        panic!("expected a JSON IPC response, got {source_resp:?}");
    };
    let source_payload = tauri::utils::config::parse::parse_json_value(
        &source_json,
        Path::new("get_library_source IPC"),
    )
    .expect("deserialize get_library_source response JSON");
    assert_eq!(source_payload["kind"], "local");
    assert_eq!(
        source_payload["localPath"].as_str(),
        data_dir.join("library").to_str()
    );
    assert!(source_payload["sshEnvId"].is_null());
    assert!(source_payload["remotePath"].is_null());

    let preview_body = tauri::utils::config::parse::parse_json_value(
        r#"{"request":{"itemId":"mcps--docs","targets":[{"agent":"codex","scope":"global","projectId":null,"sshEnvId":null,"copy":null}]}}"#,
        Path::new("preview_sync IPC"),
    )
    .expect("parse preview_sync request");
    let preview_resp = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "preview_sync".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: InvokeBody::Json(preview_body),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("preview_sync must succeed over IPC");
    let InvokeResponseBody::Json(preview_json) = preview_resp else {
        panic!("expected a JSON IPC response, got {preview_resp:?}");
    };
    let preview_items = tauri::utils::config::parse::parse_json_value(
        &preview_json,
        Path::new("preview_sync IPC response"),
    )
    .expect("deserialize preview_sync response JSON");
    let expected_sha =
        &preview_items.as_array().expect("array of preview items")[0]["expectedSha256"];

    let apply_body_str = format!(
        r#"{{"request":{{"itemId":"mcps--docs","targets":[{{"selection":{{"agent":"codex","scope":"global","projectId":null,"sshEnvId":null,"copy":null}},"expectedSha256":{expected_sha}}}]}}}}"#
    );
    let apply_body =
        tauri::utils::config::parse::parse_json_value(&apply_body_str, Path::new("apply_sync IPC"))
            .expect("parse apply_sync request");
    let apply_resp = test::get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: "apply_sync".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: webview.url().expect("webview URL"),
            body: InvokeBody::Json(apply_body),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("apply_sync must succeed over IPC");
    let InvokeResponseBody::Json(apply_json) = apply_resp else {
        panic!("expected a JSON IPC response, got {apply_resp:?}");
    };
    let apply_items = tauri::utils::config::parse::parse_json_value(
        &apply_json,
        Path::new("apply_sync IPC response"),
    )
    .expect("deserialize apply_sync response JSON");
    assert_eq!(apply_items[0]["applied"], true);
    assert!(home.join(".codex/config.toml").is_file());
    assert!(data_dir.join("library-state/sync-state.json").is_file());
    assert!(!data_dir.join("library/sync-state.json").exists());

    for cmd in [
        "get_platon_accounts",
        "get_meta_accounts",
        "get_openrouter_accounts",
        "get_codex_accounts",
    ] {
        let resp = test::get_ipc_response(
            &webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: webview.url().expect("webview URL"),
                body: Default::default(),
                headers: Default::default(),
                invoke_key: test::INVOKE_KEY.into(),
            },
        )
        .unwrap_or_else(|err| panic!("{cmd} must succeed over IPC, got {err:?}"));
        let InvokeResponseBody::Json(json) = resp else {
            panic!("expected a JSON IPC response for {cmd}, got {resp:?}");
        };
        let payload = tauri::utils::config::parse::parse_json_value(&json, Path::new(cmd))
            .unwrap_or_else(|err| panic!("deserialize {cmd} response JSON: {err}"));
        assert_eq!(
            payload.as_array().map(Vec::len),
            Some(0),
            "expected empty account list for {cmd}, got {payload:?}"
        );
    }
}

/// The other windows learn about the switch from this event.
fn assert_monitor_switch_is_announced(
    app: &tauri::App<test::MockRuntime>,
    main: &tauri::WebviewWindow<test::MockRuntime>,
) {
    use tauri::Listener as _;
    let (tx, rx) = std::sync::mpsc::channel();
    app.listen_any("system-monitor-enabled-changed", move |event| {
        let _ = tx.send(event.payload().to_owned());
    });
    test::get_ipc_response(
        main,
        InvokeRequest {
            cmd: "set_system_monitor_enabled".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: main.url().expect("webview URL"),
            body: InvokeBody::Json(serde_json::json!({ "enabled": false })),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        },
    )
    .expect("set_system_monitor_enabled must succeed over IPC");
    let payload = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the switch change is announced");
    assert_eq!(payload, "false");
}

/// The real capabilities apply here: the tray popover may call only what it is granted.
fn assert_tray_menu_is_limited(app: &tauri::App<test::MockRuntime>) {
    let tray = WebviewWindowBuilder::new(app, "tray-menu", Default::default())
        .build()
        .expect("build tray popover window");
    let invoke = |cmd: &str| {
        test::get_ipc_response(
            &tray,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: tray.url().expect("webview URL"),
                body: Default::default(),
                headers: Default::default(),
                invoke_key: test::INVOKE_KEY.into(),
            },
        )
    };
    invoke("hide_tray_menu").expect("a granted command runs from the popover");
    let denied = invoke("save_config_file").expect_err("saving configs is not granted");
    assert!(
        denied.to_string().contains("not allowed"),
        "unexpected error: {denied}"
    );
}

/// Calls the interface makes without naming a command: a double click on the title bar, and
/// releasing the updater's handle after a check.
fn assert_main_may_use_plugin_apis(main: &tauri::WebviewWindow<test::MockRuntime>) {
    for cmd in [
        "plugin:window|internal_toggle_maximize",
        "plugin:resources|close",
    ] {
        let outcome = test::get_ipc_response(
            main,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: main.url().expect("webview URL"),
                body: InvokeBody::Json(serde_json::json!({ "rid": 1 })),
                headers: Default::default(),
                invoke_key: test::INVOKE_KEY.into(),
            },
        );
        if let Err(error) = outcome {
            assert!(!error.to_string().contains("not allowed"), "{cmd}: {error}");
        }
    }
}
