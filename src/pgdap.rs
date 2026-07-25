use zed_extension_api::{
    self as zed,
    serde_json::{self, json, Value},
    Architecture, DebugAdapterBinary, DebugConfig, DebugRequest, DebugScenario,
    DebugTaskDefinition, DownloadedFileType, GithubReleaseOptions, Os,
    StartDebuggingRequestArguments, StartDebuggingRequestArgumentsRequest, Worktree,
};

const ADAPTER_NAME: &str = "pgdap";
const GITHUB_REPO: &str = "gintsgints/pgdap";

struct PgDapExtension;

impl PgDapExtension {
    fn find_binary(
        user_provided_debug_adapter_path: Option<String>,
        worktree: &Worktree,
    ) -> Result<String, String> {
        // 1. Explicit path from settings.json wins.
        if let Some(path) = user_provided_debug_adapter_path {
            return Ok(path);
        }
        // 2. A `pgdap` already on PATH (e.g. `cargo install`ed).
        if let Some(path) = worktree.which("pgdap") {
            return Ok(path);
        }
        // 3. Download a prebuilt binary from GitHub releases and cache it.
        Self::download_binary()
    }

    /// Maps the current platform to pgdap's release-asset naming
    /// (`pgdap-<version>-<arch>-<os>.{tar.gz,zip}`) and the archive type.
    fn asset_platform() -> Result<(&'static str, &'static str, DownloadedFileType), String> {
        let (os, arch) = zed::current_platform();
        let arch = match arch {
            Architecture::Aarch64 => "aarch64",
            Architecture::X8664 => "x86_64",
            Architecture::X86 => return Err("pgdap has no 32-bit x86 build".into()),
        };
        let (os, file_type) = match os {
            Os::Mac => ("apple-darwin", DownloadedFileType::GzipTar),
            Os::Linux => ("unknown-linux-gnu", DownloadedFileType::GzipTar),
            // pgdap ships only an x86_64 Windows build.
            Os::Windows => ("pc-windows-msvc", DownloadedFileType::Zip),
        };
        Ok((arch, os, file_type))
    }

    /// Executable file name inside the extracted archive.
    fn binary_name() -> &'static str {
        match zed::current_platform().0 {
            Os::Windows => "pgdap.exe",
            _ => "pgdap",
        }
    }

    fn download_binary() -> Result<String, String> {
        let (arch, os, file_type) = Self::asset_platform()?;

        let release = zed::latest_github_release(
            GITHUB_REPO,
            GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        )?;

        let asset = release
            .assets
            .iter()
            .find(|asset| asset.name.contains(arch) && asset.name.contains(os))
            .ok_or_else(|| {
                format!(
                    "no pgdap release asset for {arch}-{os} in release {}",
                    release.version
                )
            })?;

        let version_dir = format!("pgdap-{}", release.version);
        let binary_path = format!("{version_dir}/{}", Self::binary_name());

        let already_present =
            std::fs::metadata(&binary_path).map_or(false, |stat| stat.is_file());
        if !already_present {
            zed::download_file(&asset.download_url, &version_dir, file_type)
                .map_err(|e| format!("failed to download pgdap: {e}"))?;
            zed::make_file_executable(&binary_path)?;
            Self::remove_old_versions(&version_dir);
        }

        // Resolve to an absolute path: the debug session runs with cwd set to
        // the worktree root, so a path relative to the extension dir would not
        // resolve.
        Ok(std::env::current_dir()
            .map(|dir| dir.join(&binary_path).to_string_lossy().into_owned())
            .unwrap_or(binary_path))
    }

    /// Deletes cached binaries from previous releases so the extension dir does
    /// not accumulate stale versions.
    fn remove_old_versions(current_version_dir: &str) {
        let Ok(entries) = std::fs::read_dir(".") else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("pgdap-") && name != current_version_dir {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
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
