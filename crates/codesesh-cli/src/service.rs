mod control;
mod native;

pub use control::{finished, paired, report, shutdown_requested, stopping};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceRole {
    Hub,
    Worker,
}
impl ServiceRole {
    pub fn name(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Worker => "worker",
        }
    }
    fn lock_name(self) -> &'static str {
        match self {
            Self::Hub => "hub.lock",
            Self::Worker => "collector.lock",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, Serialize, Deserialize)]
pub enum Action {
    Start,
    Stop,
    Restart,
    Status,
    Open,
}
#[derive(Serialize, Deserialize)]
struct Configuration {
    version: u32,
    args: crate::options::Args,
    directory: PathBuf,
    environment: std::collections::BTreeMap<String, String>,
}
/// Lifecycle of a background service process, as published on its control
/// endpoint and in `last.json`. Hub: Starting -> DirectoryMigration ->
/// Database -> Ready. Worker: Starting -> Connecting -> Connected | Offline |
/// Paused | Recovering. Both end in Stopped or Failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    Starting,
    DirectoryMigration,
    Database,
    Ready,
    Connecting,
    Connected,
    Offline,
    Paused,
    Recovering,
    Stopped,
    Failed,
}
impl Phase {
    /// Startup is over; `start` and `status --watch` stop following here.
    fn settled(self) -> bool {
        matches!(
            self,
            Self::Ready | Self::Connected | Self::Offline | Self::Paused | Self::Recovering
        )
    }
}
impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // serde's Formatter serializer prints the wire name, so it is declared once.
        self.serialize(f)
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Descriptor {
    endpoint: String,
    token: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Report {
    pid: u32,
    phase: Phase,
    detail: String,
    progress: Option<(u64, u64)>,
    url: Option<String>,
    updated_at: i64,
    stopping: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StatusState {
    Running,
    Stopped,
    NotResponding,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct StatusProgress {
    done: u64,
    total: u64,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct LastExit {
    pid: u32,
    phase: Phase,
    detail: String,
    updated_at: i64,
}
impl From<Report> for LastExit {
    fn from(report: Report) -> Self {
        Self {
            pid: report.pid,
            phase: report.phase,
            detail: report.detail,
            updated_at: report.updated_at,
        }
    }
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct StatusOutput {
    role: ServiceRole,
    state: StatusState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phase: Option<Phase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    progress: Option<StatusProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stopping: Option<bool>,
    service_log: String,
    application_log_dir: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    service_manager: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_exit: Option<LastExit>,
}
const SERVICE_LOG_MAX_BYTES: u64 = 5 * 1024 * 1024;

fn root(home: &Path) -> PathBuf {
    codesesh_core::app_paths::root(home).join("services")
}
fn path(home: &Path, role: ServiceRole, suffix: &str) -> PathBuf {
    root(home).join(format!("{}.{}", role.name(), suffix))
}
fn rotate_service_log(path: &Path, max_bytes: u64) -> std::io::Result<()> {
    let size = match std::fs::metadata(path) {
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if size <= max_bytes {
        return Ok(());
    }
    let mut rotated = path.as_os_str().to_os_string();
    rotated.push(".1");
    std::fs::rename(path, PathBuf::from(rotated))
}
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().context("Missing service directory")?)?;
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&temporary, path)?;
    Ok(())
}
fn load(home: &Path, role: ServiceRole) -> Result<Configuration> {
    let mut config: Configuration =
        serde_json::from_slice(&std::fs::read(path(home, role, "json")).context(
            "No saved service configuration. Start Hub, or start Worker with --hub, first.",
        )?)?;
    ensure!(
        config.version == 1,
        "Unsupported service configuration version"
    );
    for (key, value) in &mut config.environment {
        *value = native::service_value(key, value).into_owned();
    }
    Ok(config)
}
fn selection(args: &crate::options::Args) -> Option<(ServiceRole, Action)> {
    match args.command.as_ref()? {
        crate::options::Role::Hub {
            action: Some(action),
            ..
        } => Some((ServiceRole::Hub, *action)),
        crate::options::Role::Worker {
            action: Some(action),
            ..
        } => Some((ServiceRole::Worker, *action)),
        _ => None,
    }
}
async fn request(home: &Path, role: ServiceRole, stop: bool) -> Result<Report> {
    let descriptor: Descriptor =
        serde_json::from_slice(&std::fs::read(path(home, role, "runtime.json"))?)?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()?;
    let request = if stop {
        client.post(format!("{}/stop", descriptor.endpoint))
    } else {
        client.get(format!("{}/status", descriptor.endpoint))
    };
    Ok(request
        .bearer_auth(&descriptor.token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}
fn display(role: ServiceRole, report: &Report) {
    println!(
        "{}: {}{} (PID {})",
        role.name(),
        report.phase,
        if report.stopping { ", stopping" } else { "" },
        report.pid
    );
    println!("{}", report.detail);
    if let Some((done, total)) = report.progress {
        println!(
            "Progress: {done}/{total} ({:.0}%)",
            done as f64 * 100.0 / total.max(1) as f64
        );
    }
    if let Some(url) = &report.url {
        println!("Console: {url}");
    }
}

fn log_paths(home: &Path, role: ServiceRole) -> (PathBuf, PathBuf) {
    let service_log = path(home, role, "log");
    let application_log_dir = load(home, role)
        .ok()
        .and_then(|config| {
            config
                .environment
                .get("CODESESH_LOG_DIR")
                .map(|directory| config.directory.join(directory))
        })
        .unwrap_or_else(|| codesesh_core::app_paths::root(home).join("logs"));
    (service_log, application_log_dir)
}

fn last_failed_exit(home: &Path, role: ServiceRole) -> Option<Report> {
    let bytes = std::fs::read(path(home, role, "last.json")).ok()?;
    let last = serde_json::from_slice::<Report>(&bytes).ok()?;
    (last.phase == Phase::Failed).then_some(last)
}

fn build_status(
    home: &Path,
    role: ServiceRole,
    report: Option<Report>,
    enabled: bool,
    service_manager: Option<String>,
) -> StatusOutput {
    let (service_log, application_log_dir) = log_paths(home, role);
    let service_log = service_log.to_string_lossy().into_owned();
    let application_log_dir = application_log_dir.to_string_lossy().into_owned();
    match report {
        Some(report) => StatusOutput {
            role,
            state: StatusState::Running,
            pid: Some(report.pid),
            phase: Some(report.phase),
            detail: Some(report.detail),
            progress: report
                .progress
                .map(|(done, total)| StatusProgress { done, total }),
            url: report.url,
            updated_at: Some(report.updated_at),
            stopping: Some(report.stopping),
            service_log,
            application_log_dir,
            service_manager: None,
            last_exit: None,
        },
        None => StatusOutput {
            role,
            state: if enabled {
                StatusState::NotResponding
            } else {
                StatusState::Stopped
            },
            pid: None,
            phase: None,
            detail: None,
            progress: None,
            url: None,
            updated_at: None,
            stopping: None,
            service_log,
            application_log_dir,
            service_manager: service_manager
                .map(|output| output.trim().to_owned())
                .filter(|output| !output.is_empty()),
            last_exit: last_failed_exit(home, role).map(LastExit::from),
        },
    }
}

async fn collect_status(home: &Path, role: ServiceRole) -> Result<StatusOutput> {
    let report = request(home, role, false).await.ok();
    let enabled = report.is_none() && path(home, role, "enabled").exists();
    let service_manager = if enabled {
        Some(native::status(home, role).await?)
    } else {
        None
    };
    Ok(build_status(home, role, report, enabled, service_manager))
}

fn display_logs(home: &Path, role: ServiceRole) {
    let (service_log, application_log_dir) = log_paths(home, role);
    println!("Service stdout/stderr: {}", service_log.display());
    println!(
        "Application logs: {} (codesesh-*.log)",
        application_log_dir.display()
    );
}

pub async fn dispatch(args: &crate::options::Args, home: &Path) -> Result<bool> {
    let Some((role, action)) = selection(args) else {
        return Ok(false);
    };
    ensure!(
        !args.watch || action == Action::Status,
        "--watch is only supported with status"
    );
    ensure!(
        !args.json || action == Action::Status,
        "--json is only supported with status"
    );
    ensure!(
        !(args.watch && args.json),
        "--watch and --json cannot be used together"
    );
    match action {
        Action::Status => show_status(home, role, args.watch, args.json).await?,
        Action::Open => open_console(home, role).await?,
        Action::Start | Action::Stop | Action::Restart => {
            start_or_stop(args, home, role, action).await?
        }
    }
    Ok(true)
}

async fn show_status(home: &Path, role: ServiceRole, watch: bool, json: bool) -> Result<()> {
    if json {
        let status = collect_status(home, role).await?;
        println!("{}", serde_json::to_string(&status)?);
        return Ok(());
    }
    display_logs(home, role);
    if watch && request(home, role, false).await.is_ok() {
        return watch_status(home, role, None).await;
    }
    match request(home, role, false).await {
        Ok(report) => display(role, &report),
        Err(_) => {
            let enabled = path(home, role, "enabled").exists();
            if enabled {
                println!("{}: not responding", role.name());
                println!("{}", native::status(home, role).await?);
            } else {
                println!("{}: stopped", role.name());
                println!("Start with: codesesh {} start", role.name());
            }
            if let Some(last) = last_failed_exit(home, role) {
                println!("Last exit: {} — {}", last.phase, last.detail);
            }
        }
    }
    Ok(())
}

async fn open_console(home: &Path, role: ServiceRole) -> Result<()> {
    ensure!(role == ServiceRole::Hub, "Only Hub has a Web console");
    let report = request(home, role, false)
        .await
        .context("Hub is not running")?;
    crate::open_browser(
        report
            .url
            .as_deref()
            .context("Hub is still initializing; use hub status --watch")?,
    )
    .await
}

async fn start_or_stop(
    args: &crate::options::Args,
    home: &Path,
    role: ServiceRole,
    action: Action,
) -> Result<()> {
    let _action_lock = crate::node_identity::lock(home, &format!("service-{}.lock", role.name()))?;
    if matches!(action, Action::Stop | Action::Restart) {
        stop_service(home, role).await?;
        if action == Action::Stop {
            println!("{}: stopped", role.name());
            return Ok(());
        }
    } else if let Ok(report) = request(home, role, false).await {
        display(role, &report);
        println!("Already started. Use restart to restart the saved configuration.");
        return Ok(());
    }
    start_service(args, home, role, action).await
}

async fn stop_service(home: &Path, role: ServiceRole) -> Result<()> {
    if request(home, role, true).await.is_ok() {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while request(home, role, false).await.is_ok() {
            ensure!(
                tokio::time::Instant::now() < deadline,
                "Stop requested; the current operation is still finishing. Check status before restarting. No process was forcibly killed."
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    native::stop(home, role).await?;
    let _stopped = crate::node_identity::lock(home, role.lock_name())
        .context("Service process is still running; stop was not confirmed")?;
    match std::fs::remove_file(path(home, role, "enabled")) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

async fn start_service(
    args: &crate::options::Args,
    home: &Path,
    role: ServiceRole,
    action: Action,
) -> Result<()> {
    let _mode = crate::node_identity::mode_lock(home, true)?;
    let role_lock = crate::node_identity::lock(home, role.lock_name())?;
    let (config, pairing) = configure(args, home, role, action)?;
    write_private(
        &path(home, role, "json"),
        &serde_json::to_vec_pretty(&config)?,
    )?;
    if let Some(token) = pairing {
        write_private(&path(home, role, "pairing"), token.as_bytes())?;
    }
    if role == ServiceRole::Hub && !args.no_open {
        write_private(&path(home, role, "open"), b"open")?;
    }
    let log = path(home, role, "log");
    rotate_service_log(&log, SERVICE_LOG_MAX_BYTES)?;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&log)?;
    match std::fs::remove_file(path(home, role, "last.json")) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    drop(role_lock);
    native::start(home, role).await?;
    write_private(&path(home, role, "enabled"), b"enabled")?;
    println!("{}: starting in the background.", role.name());
    if role == ServiceRole::Hub && config.args.remote_access && config.args.no_auth {
        eprintln!("{}", crate::options::NO_AUTH_REMOTE_WARNING);
    }
    display_logs(home, role);
    watch_status(home, role, Some(Duration::from_secs(10))).await
}

fn configure(
    args: &crate::options::Args,
    home: &Path,
    role: ServiceRole,
    action: Action,
) -> Result<(Configuration, Option<String>)> {
    let saved = saved_configuration(args, home, role, action)?;
    let mut configured = saved
        .as_ref()
        .map(|config| config.args.clone())
        .unwrap_or_else(|| args.clone());
    let pairing = match configured
        .command
        .as_mut()
        .context("Missing service role")?
    {
        crate::options::Role::Hub {
            action,
            recover_data,
            ..
        } => {
            *action = None;
            ensure!(
                !*recover_data,
                "Run hub --recover-data in the foreground once before starting the service"
            );
            None
        }
        crate::options::Role::Worker {
            action,
            hub,
            pair_token,
            pair_token_stdin,
            ..
        } => {
            *action = None;
            worker_pairing(home, hub, pair_token, pair_token_stdin)?
        }
    };
    configured.watch = false;
    configured.service_run = None;
    configured.no_open = true;
    configured.plan()?;
    let config = Configuration {
        version: 1,
        args: configured,
        directory: saved
            .as_ref()
            .map(|config| config.directory.clone())
            .unwrap_or(std::env::current_dir()?),
        environment: saved
            .map(|config| config.environment)
            .unwrap_or_else(native::environment),
    };
    Ok((config, pairing))
}

fn saved_configuration(
    args: &crate::options::Args,
    home: &Path,
    role: ServiceRole,
    action: Action,
) -> Result<Option<Configuration>> {
    let default_hub_start = {
        use clap::Parser;
        let mut defaults = crate::options::Args::parse_from(["codesesh", "hub", "start"]);
        defaults.no_open = args.no_open;
        serde_json::to_value(&defaults)? == serde_json::to_value(args)?
    };
    let reuse = (default_hub_start && path(home, role, "json").exists())
        || action == Action::Restart
        || matches!(
            &args.command,
            Some(crate::options::Role::Worker { hub: None, .. })
        );
    if !reuse || (role == ServiceRole::Worker && !path(home, role, "json").exists()) {
        return Ok(None);
    }
    load(home, role).map(Some)
}

fn worker_pairing(
    home: &Path,
    hub: &mut Option<String>,
    pair_token: &mut Option<String>,
    pair_token_stdin: &mut bool,
) -> Result<Option<String>> {
    if hub.is_none() {
        let worker_path = codesesh_core::app_paths::root(home).join("worker.db");
        let binding = if worker_path.exists() {
            codesesh_core::sync::WorkerStore::open(&worker_path)?.binding()?
        } else {
            None
        };
        let (origin, _) = binding.context("Worker has not been paired yet. Start with: codesesh worker start --hub <Hub URL> --pair-token-stdin")?;
        eprintln!("Using existing Worker pairing: {origin}");
        *hub = Some(origin);
    }
    let mut pairing = pair_token
        .take()
        .or_else(|| std::env::var("CODESESH_PAIRING_TOKEN").ok());
    if *pair_token_stdin {
        eprintln!("Pairing token:");
        let mut token = String::new();
        use std::io::{BufRead, Read};
        std::io::stdin().lock().take(512).read_line(&mut token)?;
        pairing = Some(token.trim().to_owned());
        *pair_token_stdin = false;
    }
    if let Some(token) = &pairing {
        ensure!(token.len() == 64, "Invalid pairing token length");
    }
    Ok(pairing)
}

async fn watch_status(home: &Path, role: ServiceRole, limit: Option<Duration>) -> Result<()> {
    use indicatif::{ProgressBar, ProgressStyle};
    let bar = ProgressBar::new_spinner();
    bar.enable_steady_tick(Duration::from_millis(100));
    let started = tokio::time::Instant::now();
    let mut previous = String::new();
    let mut last_output = tokio::time::Instant::now();
    let mut missing_since = None;
    loop {
        if let Ok(report) = request(home, role, false).await {
            missing_since = None;
            bar.set_message(format!(
                "{}: {} — {}",
                role.name(),
                report.phase,
                report.detail
            ));
            if let Some((done, total)) = report.progress {
                bar.set_style(ProgressStyle::with_template(
                    "{msg} [{bar:24}] {pos}/{len} ({percent}%) {elapsed}",
                )?);
                bar.set_length(total);
                bar.set_position(done);
            } else {
                bar.set_style(ProgressStyle::with_template("{spinner} {msg} {elapsed}")?);
            }
            use std::io::IsTerminal;
            if previous != report.detail
                || (!std::io::stderr().is_terminal()
                    && last_output.elapsed() >= Duration::from_secs(5))
            {
                eprintln!(
                    "{}: {}{}",
                    role.name(),
                    report.detail,
                    report
                        .progress
                        .map(|(done, total)| format!(
                            " {done}/{total} ({:.0}%)",
                            done as f64 * 100.0 / total.max(1) as f64
                        ))
                        .unwrap_or_default()
                );
                previous = report.detail.clone();
                last_output = tokio::time::Instant::now();
            }
            if report.phase.settled() {
                bar.finish_and_clear();
                display(role, &report);
                return Ok(());
            }
        } else {
            let missing = missing_since.get_or_insert_with(tokio::time::Instant::now);
            if missing.elapsed() >= Duration::from_secs(3) {
                if let Ok(bytes) = std::fs::read(path(home, role, "last.json"))
                    && let Ok(last) = serde_json::from_slice::<Report>(&bytes)
                    && chrono::Utc::now().timestamp_millis() - last.updated_at
                        < started.elapsed().as_millis() as i64 + 1000
                {
                    bar.finish_and_clear();
                    display(role, &last);
                    ensure!(
                        last.phase != Phase::Failed,
                        "Service failed. Service stdout/stderr: {}",
                        path(home, role, "log").display()
                    );
                    return Ok(());
                }
                if limit.is_none() {
                    bar.finish_and_clear();
                    anyhow::bail!(
                        "Service is no longer responding. Use status and inspect {}",
                        path(home, role, "log").display()
                    );
                }
            }
        }
        if limit.is_some_and(|limit| started.elapsed() >= limit) {
            bar.finish_and_clear();
            println!(
                "Still starting. Follow progress with: codesesh {} status --watch",
                role.name()
            );
            return Ok(());
        }
        tokio::select! {_=tokio::signal::ctrl_c()=>{bar.finish_and_clear();return Ok(());},_=tokio::time::sleep(Duration::from_millis(250))=>{}}
    }
}

pub async fn boot(role: ServiceRole, home: &Path) -> Result<crate::options::Args> {
    let config = load(home, role)?;
    control::start(home, role).await?;
    let mut args = config.args;
    if let Some(crate::options::Role::Worker { pair_token, .. }) = &mut args.command {
        let secret = path(home, role, "pairing");
        if secret.exists() {
            *pair_token = Some(std::fs::read_to_string(&secret)?);
        }
    }
    Ok(args)
}

pub fn prepare_process() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let Some(index) = args.iter().position(|arg| arg == "--service-run") else {
        return Ok(());
    };
    let role = match args.get(index + 1).map(String::as_str) {
        Some("hub") => ServiceRole::Hub,
        Some("worker") => ServiceRole::Worker,
        _ => anyhow::bail!("Invalid service role"),
    };
    let environment = codesesh_core::discovery::PathEnvironment::current()?;
    let config = load(&environment.home, role)?;
    std::env::set_current_dir(&config.directory)?;
    for (key, value) in config.environment {
        // This runs before the Tokio runtime or any application threads are created.
        unsafe {
            std::env::set_var(key, value);
        }
    }
    Ok(())
}

pub fn take_open_request(home: &Path) -> bool {
    std::fs::remove_file(path(home, ServiceRole::Hub, "open")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_service_path_drops_temporary_and_relative_entries() {
        use clap::Parser;
        let home = tempfile::tempdir().unwrap();
        let kept = std::env::current_dir().unwrap().join("bin");
        let saved = std::env::join_paths([
            std::env::temp_dir().join("smoke-data/bin"),
            "relative/bin".into(),
            kept.clone(),
        ])
        .unwrap();
        let config = Configuration {
            version: 1,
            args: crate::options::Args::parse_from(["codesesh", "worker", "start"]),
            directory: home.path().into(),
            environment: [("PATH".into(), saved.to_string_lossy().into_owned())].into(),
        };
        write_private(
            &path(home.path(), ServiceRole::Worker, "json"),
            &serde_json::to_vec(&config).unwrap(),
        )
        .unwrap();
        assert_eq!(
            load(home.path(), ServiceRole::Worker).unwrap().environment["PATH"],
            kept.to_string_lossy()
        );
    }

    #[test]
    fn rotate_service_log_preserves_small_files_and_overwrites_backup_when_oversized() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("worker.log");
        let backup = dir.path().join("worker.log.1");

        // Missing file is a no-op.
        rotate_service_log(&log, 10).unwrap();
        assert!(!log.exists());
        assert!(!backup.exists());

        // Below or equal to threshold stays untouched.
        std::fs::write(&log, b"0123456789").unwrap();
        rotate_service_log(&log, 10).unwrap();
        assert_eq!(std::fs::read(&log).unwrap(), b"0123456789");
        assert!(!backup.exists());

        // Above threshold rotates to `.log.1`.
        std::fs::write(&log, b"0123456789a").unwrap();
        rotate_service_log(&log, 10).unwrap();
        assert!(!log.exists());
        assert_eq!(std::fs::read(&backup).unwrap(), b"0123456789a");

        // Subsequent rotation overwrites the existing `.log.1`.
        std::fs::write(&log, b"new-oversized-log").unwrap();
        rotate_service_log(&log, 10).unwrap();
        assert!(!log.exists());
        assert_eq!(std::fs::read(&backup).unwrap(), b"new-oversized-log");
    }

    #[test]
    fn status_output_serializes_running_stopped_and_not_responding_states() {
        use clap::Parser;
        use serde_json::json;

        let home = tempfile::tempdir().unwrap();
        let config = Configuration {
            version: 1,
            args: crate::options::Args::parse_from(["codesesh", "hub", "start"]),
            directory: home.path().into(),
            environment: [("CODESESH_LOG_DIR".into(), "custom-logs".into())].into(),
        };
        write_private(
            &path(home.path(), ServiceRole::Hub, "json"),
            &serde_json::to_vec(&config).unwrap(),
        )
        .unwrap();

        let expected_service_log = path(home.path(), ServiceRole::Hub, "log")
            .to_string_lossy()
            .into_owned();
        let expected_app_logs = home
            .path()
            .join("custom-logs")
            .to_string_lossy()
            .into_owned();

        let failed_last = Report {
            pid: 99,
            phase: Phase::Failed,
            detail: "Address already in use".into(),
            progress: None,
            url: None,
            updated_at: 1_700_000_000_000,
            stopping: false,
        };
        write_private(
            &path(home.path(), ServiceRole::Hub, "last.json"),
            &serde_json::to_vec(&failed_last).unwrap(),
        )
        .unwrap();

        let running = build_status(
            home.path(),
            ServiceRole::Hub,
            Some(Report {
                pid: 4242,
                phase: Phase::DirectoryMigration,
                detail: "Migrating".into(),
                progress: Some((3, 10)),
                url: Some("http://127.0.0.1:4521".into()),
                updated_at: 1_700_000_001_000,
                stopping: true,
            }),
            true,
            Some("ignored".into()),
        );
        assert_eq!(
            serde_json::to_value(&running).unwrap(),
            json!({
                "role": "hub",
                "state": "running",
                "pid": 4242,
                "phase": "directory-migration",
                "detail": "Migrating",
                "progress": { "done": 3, "total": 10 },
                "url": "http://127.0.0.1:4521",
                "updated_at": 1_700_000_001_000_i64,
                "stopping": true,
                "service_log": expected_service_log,
                "application_log_dir": expected_app_logs,
            })
        );

        let not_responding = build_status(
            home.path(),
            ServiceRole::Hub,
            None,
            true,
            Some("state = not running\n".into()),
        );
        assert_eq!(
            serde_json::to_value(&not_responding).unwrap(),
            json!({
                "role": "hub",
                "state": "not-responding",
                "service_log": expected_service_log,
                "application_log_dir": expected_app_logs,
                "service_manager": "state = not running",
                "last_exit": {
                    "pid": 99,
                    "phase": "failed",
                    "detail": "Address already in use",
                    "updated_at": 1_700_000_000_000_i64,
                },
            })
        );

        let stopped_after_failure = build_status(home.path(), ServiceRole::Hub, None, false, None);
        assert_eq!(
            serde_json::to_value(&stopped_after_failure).unwrap(),
            json!({
                "role": "hub",
                "state": "stopped",
                "service_log": expected_service_log,
                "application_log_dir": expected_app_logs,
                "last_exit": {
                    "pid": 99,
                    "phase": "failed",
                    "detail": "Address already in use",
                    "updated_at": 1_700_000_000_000_i64,
                },
            })
        );

        let clean_last = Report {
            phase: Phase::Stopped,
            detail: "Service exited normally".into(),
            ..failed_last
        };
        write_private(
            &path(home.path(), ServiceRole::Hub, "last.json"),
            &serde_json::to_vec(&clean_last).unwrap(),
        )
        .unwrap();
        let stopped_clean = build_status(home.path(), ServiceRole::Hub, None, false, None);
        assert_eq!(
            serde_json::to_value(&stopped_clean).unwrap(),
            json!({
                "role": "hub",
                "state": "stopped",
                "service_log": expected_service_log,
                "application_log_dir": expected_app_logs,
            })
        );
    }

    #[tokio::test]
    async fn collect_status_reads_running_control_endpoint() {
        use axum::{Json, Router, http::HeaderMap, http::StatusCode, routing::get};

        let home = tempfile::tempdir().unwrap();
        let token = "test-control-token";
        let expected_report = Report {
            pid: 7777,
            phase: Phase::Connected,
            detail: "Connected to http://127.0.0.1:4521".into(),
            progress: None,
            url: None,
            updated_at: 1_700_000_002_000,
            stopping: false,
        };
        let served_report = expected_report.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let app = Router::new().route(
                "/status",
                get(move |headers: HeaderMap| {
                    let report = served_report.clone();
                    async move {
                        let auth = headers
                            .get("authorization")
                            .and_then(|value| value.to_str().ok());
                        if auth != Some(&format!("Bearer {token}")) {
                            return Err(StatusCode::UNAUTHORIZED);
                        }
                        Ok(Json(report))
                    }
                }),
            );
            let _ = axum::serve(listener, app).await;
        });

        write_private(
            &path(home.path(), ServiceRole::Worker, "runtime.json"),
            &serde_json::to_vec(&Descriptor {
                endpoint: format!("http://{address}"),
                token: token.into(),
            })
            .unwrap(),
        )
        .unwrap();

        let status = collect_status(home.path(), ServiceRole::Worker)
            .await
            .unwrap();
        server.abort();

        assert_eq!(status.role, ServiceRole::Worker);
        assert_eq!(status.state, StatusState::Running);
        assert_eq!(status.pid, Some(expected_report.pid));
        assert_eq!(status.phase, Some(Phase::Connected));
        assert_eq!(
            status.detail.as_deref(),
            Some(expected_report.detail.as_str())
        );
        assert_eq!(status.updated_at, Some(expected_report.updated_at));
        assert_eq!(status.stopping, Some(false));
        assert!(status.url.is_none());
        assert!(status.progress.is_none());
        assert!(status.last_exit.is_none());
    }

    #[tokio::test]
    async fn dispatch_rejects_invalid_json_flag_combinations() {
        use clap::Parser;
        let home = tempfile::tempdir().unwrap();

        for argv in [
            ["codesesh", "hub", "status", "--watch", "--json"].as_slice(),
            ["codesesh", "worker", "status", "--watch", "--json"].as_slice(),
            ["codesesh", "hub", "stop", "--json"].as_slice(),
            ["codesesh", "worker", "open", "--json"].as_slice(),
        ] {
            let args = crate::options::Args::parse_from(argv);
            assert!(dispatch(&args, home.path()).await.is_err(), "{argv:?}");
        }
    }
}
