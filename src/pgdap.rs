use zed_extension_api::{
    self as zed,
    serde_json::{self, json, Value},
    DebugAdapterBinary, DebugConfig, DebugRequest, DebugScenario, DebugTaskDefinition,
    StartDebuggingRequestArguments, StartDebuggingRequestArgumentsRequest, Worktree,
};

const ADAPTER_NAME: &str = "pgdap";

struct PgDapExtension;

impl PgDapExtension {
    fn find_binary(
        user_provided_debug_adapter_path: Option<String>,
        worktree: &Worktree,
    ) -> Result<String, String> {
        if let Some(path) = user_provided_debug_adapter_path {
            return Ok(path);
        }
        worktree.which("pgdap").ok_or_else(|| {
            concat!(
                "pgdap binary not found. Build it with `cargo install --path .` from the pgdap ",
                "repository (or `cargo build --release` and put it on PATH), or point Zed at it ",
                "in settings.json:\n",
                "{ \"dap\": { \"pgdap\": { \"binary\": \"/path/to/pgdap\" } } }"
            )
            .to_string()
        })
    }

    fn request_kind(config: &Value) -> Result<StartDebuggingRequestArgumentsRequest, String> {
        match config.get("request").and_then(Value::as_str) {
            Some("launch") | None => Ok(StartDebuggingRequestArgumentsRequest::Launch),
            Some(other) => Err(format!(
                "pgdap only supports \"launch\" (it calls the function itself); got \"{other}\""
            )),
        }
    }
}

impl zed::Extension for PgDapExtension {
    fn new() -> Self {
        Self
    }

    fn dap_request_kind(
        &mut self,
        adapter_name: String,
        config: serde_json::Value,
    ) -> Result<StartDebuggingRequestArgumentsRequest, String> {
        if adapter_name != ADAPTER_NAME {
            return Err(format!("unknown adapter: {adapter_name}"));
        }
        Self::request_kind(&config)
    }

    fn dap_config_to_scenario(&mut self, config: DebugConfig) -> Result<DebugScenario, String> {
        if config.adapter != ADAPTER_NAME {
            return Err(format!("unknown adapter: {}", config.adapter));
        }
        let obj = match &config.request {
            DebugRequest::Attach(_) => {
                return Err(
                    "pgdap does not support attach; use launch with a `function` to call".into(),
                );
            }
            // A generic launch config has no pldebugger-specific fields; treat
            // `program` as the function signature and leave connectionString to
            // be filled in via debug.json.
            DebugRequest::Launch(launch) => json!({
                "request": "launch",
                "function": launch.program,
                "stopOnEntry": config.stop_on_entry.unwrap_or_default(),
            }),
        };
        Ok(DebugScenario {
            adapter: config.adapter,
            label: config.label,
            build: None,
            config: obj.to_string(),
            tcp_connection: None,
        })
    }

    fn get_dap_binary(
        &mut self,
        adapter_name: String,
        config: DebugTaskDefinition,
        user_provided_debug_adapter_path: Option<String>,
        worktree: &Worktree,
    ) -> Result<DebugAdapterBinary, String> {
        if adapter_name != ADAPTER_NAME {
            return Err(format!("unknown adapter: {adapter_name}"));
        }

        let configuration: Value = serde_json::from_str(&config.config)
            .map_err(|e| format!("invalid JSON configuration: {e}"))?;

        for key in ["connectionString", "function"] {
            if configuration.get(key).and_then(Value::as_str).is_none() {
                return Err(format!("missing required launch field `{key}`"));
            }
        }

        let command = Self::find_binary(user_provided_debug_adapter_path, worktree)?;

        let mut envs = Vec::new();
        if configuration.get("log").and_then(Value::as_bool) == Some(true) {
            envs.push(("RUST_LOG".to_string(), "debug".to_string()));
        }
        // pgdap falls back to PGPASSWORD when connectionString has no password;
        // forward it from the user's shell so secrets can stay out of debug.json.
        if let Some(pw) = worktree
            .shell_env()
            .into_iter()
            .find_map(|(k, v)| (k == "PGPASSWORD").then_some(v))
        {
            envs.push(("PGPASSWORD".to_string(), pw));
        }

        Ok(DebugAdapterBinary {
            command: Some(command),
            arguments: Vec::new(),
            // pgdap speaks DAP over stdio; no TCP connection.
            connection: None,
            cwd: Some(worktree.root_path()),
            envs,
            request_args: StartDebuggingRequestArguments {
                request: Self::request_kind(&configuration)?,
                configuration: configuration.to_string(),
            },
        })
    }
}

zed::register_extension!(PgDapExtension);
