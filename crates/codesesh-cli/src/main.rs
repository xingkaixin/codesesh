mod assets;
mod cache_open;
mod http;
mod logging;
mod mcp;
mod migration;
mod node_identity;
mod options;
mod pricing_refresh;
mod query;
mod service;
mod trace;
mod usage;
mod worker;
use anyhow::{Context, Result};
use base64::Engine;
use clap::Parser;
use codesesh_core::{
    discovery::{self, AgentScanner, AgentSource, PathEnvironment, ScanOptions},
    pricing::{Pricing, PricingController},
    runtime::{self, Runtime},
    state::StateStore,
};
use logging::AppLogger;
use std::{
    collections::HashSet,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

#[cfg(any(target_os = "macos", test))]
fn needs_space_efficient_allocator(args: &options::Args) -> bool {
    if args.service_run.is_some() {
        return true;
    }
    match &args.command {
        None => !args.json,
        Some(options::Role::Mcp) => true,
        Some(options::Role::Hub { action, .. } | options::Role::Worker { action, .. }) => {
            action.is_none()
        }
        Some(
            options::Role::Search { .. } | options::Role::Show { .. } | options::Role::Usage { .. },
        ) => false,
    }
}

fn uses_single_thread_runtime(args: &options::Args) -> bool {
    args.service_run.is_none()
        && matches!(
            args.command,
            Some(
                options::Role::Search { .. }
                    | options::Role::Show { .. }
                    | options::Role::Usage { .. }
                    | options::Role::Mcp
            )
        )
}

fn main() {
    let args = match parse_args() {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
    };
    #[cfg(target_os = "macos")]
    if needs_space_efficient_allocator(&args) && std::env::var_os("MallocSpaceEfficient").is_none()
    {
        use std::os::unix::process::CommandExt;
        // libmalloc reads this before main; exec preserves the PID and inherited I/O.
        let error = match std::env::current_exe() {
            Ok(executable) => std::process::Command::new(executable)
                .args(std::env::args_os().skip(1))
                .env("MallocSpaceEfficient", "1")
                .exec(),
            Err(error) => error,
        };
        eprintln!("codesesh: cannot initialize the allocator: {error}");
        std::process::exit(1);
    }
    if let Err(error) = service::prepare_process() {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
    let result = if uses_single_thread_runtime(&args) {
        match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(run(args)),
            Err(error) => Err(error.into()),
        }
    } else {
        match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(run(args)),
            Err(error) => Err(error.into()),
        }
    };
    let result = if service::stopping() { Ok(()) } else { result };
    service::finished(result.as_ref().err());
    if let Err(error) = &result {
        eprintln!("{error:#}");
        if let Some(logger) = logging::current() {
            logger.error(
                "cli.fatal",
                &serde_json::json!({"error":format!("{error:#}")}),
            );
        }
    }
    if let Some(logger) = logging::current() {
        let _ = logger.shutdown();
    }
    if result.is_err() {
        std::process::exit(1);
    }
}

async fn run(mut args: options::Args) -> Result<()> {
    let started = Instant::now();
    let environment = PathEnvironment::current()?;
    if let Some(role) = args.service_run {
        args = service::boot(role, &environment.home).await?;
    } else if service::dispatch(&args, &environment.home).await? {
        return Ok(());
    }
    match &args.command {
        Some(options::Role::Search {
            query: query_terms,
            tags,
            tools,
            file_kind,
            limit,
        }) => {
            return query::run_search_cli(
                &args,
                &environment,
                query_terms,
                tags,
                tools,
                file_kind.as_deref(),
                *limit,
            )
            .await;
        }
        Some(options::Role::Show {
            reference,
            offset,
            limit,
            role,
            no_tools,
        }) => {
            return query::run_show_cli(
                &args,
                &environment,
                reference,
                *offset,
                *limit,
                *role,
                *no_tools,
            )
            .await;
        }
        Some(options::Role::Usage {
            mode,
            breakdown,
            timezone,
            limit,
        }) => {
            return usage::run_usage_cli(
                &args,
                &environment,
                *mode,
                *breakdown,
                timezone.as_deref(),
                *limit,
            )
            .await;
        }
        Some(options::Role::Mcp) => {
            return mcp::run(environment, !args.cache || args.no_cache).await;
        }
        _ => {}
    }
    let plan = args.plan()?;
    let _mode_lock = node_identity::mode_lock(
        &environment.home,
        args.command
            .as_ref()
            .is_some_and(options::Role::is_distributed),
    )?;
    let migration_warnings = migration::run(&args, &environment.home).await?;
    let logger = start_logging(&args, &plan, migration_warnings, started)?;
    if let Some(options::Role::Worker {
        hub,
        name,
        pair_token,
        pair_token_stdin,
        history,
        ..
    }) = &args.command
    {
        return worker::run(
            &environment,
            &plan.agents,
            hub.as_deref().context("Worker requires --hub")?,
            name.as_deref(),
            pair_token.as_deref(),
            *pair_token_stdin,
            *history,
        )
        .await;
    }
    let hub_enabled = matches!(args.command, Some(options::Role::Hub { .. }));
    let scan_local = !hub_enabled;
    let _hub_lock = (!args.json)
        .then(|| node_identity::lock(&environment.home, "hub.lock"))
        .transpose()?;
    let _collector_lock = (scan_local
        && (!args.json
            || codesesh_core::app_paths::root(&environment.home)
                .join("worker.db")
                .exists()))
    .then(|| node_identity::lock(&environment.home, "collector.lock"))
    .transpose()?;
    let saved = open_user_state(&environment.home, logger).await?;
    let overrides = saved
        .as_ref()
        .map(|store| store.list_model_price_overrides().unwrap_or_default())
        .unwrap_or_default();
    let pricing_home = environment.home.clone();
    let pricing_task =
        tokio::task::spawn_blocking(move || load_pricing(&pricing_home, overrides, logger));
    let cache_result = prepare_cache(&args, &environment.home, hub_enabled, logger).await;
    let (pricing_controller, pricing) = pricing_task.await??;
    let (cache_path, mut _temporary, cache_fast_checked) = cache_result?;
    let local_source = if scan_local {
        resume_local_source(&environment.home, &cache_path, &pricing).await?
    } else {
        codesesh_core::model::local_source_node_id()
    };
    if service::stopping() {
        return Ok(());
    }
    let sources = if scan_local {
        discovery::selected_sources(&environment, &plan.agents)
    } else {
        Vec::new()
    };
    if args.json {
        drop(saved);
        return run_json(
            args,
            plan,
            sources,
            pricing,
            cache_path,
            local_source,
            logger,
        )
        .await;
    }
    let enabled_agents = enabled_agents(&sources, &plan.agents, hub_enabled);
    let runtime_sources_list = runtime_sources(
        sources,
        &cache_path,
        &pricing_controller,
        &local_source,
        &plan,
    )?;
    let runtime_started = Instant::now();
    let runtime = match start_runtime(
        &args,
        &environment.home,
        hub_enabled,
        cache_path.clone(),
        runtime_sources_list,
    )
    .await
    {
        Ok(runtime) => runtime,
        Err(_) if !hub_enabled && cache_fast_checked => {
            // Standalone fast check skipped full Cache::open; fall back to cache_open::choose on error.
            let retry_path = cache_path;
            let (fallback_path, fallback_cleanup) =
                tokio::task::spawn_blocking(move || cache_open::choose(&retry_path)).await??;
            if let Some(dir) = fallback_cleanup {
                _temporary = Some(dir);
            }
            let retry_sources = runtime_sources(
                discovery::selected_sources(&environment, &plan.agents),
                &fallback_path,
                &pricing_controller,
                &local_source,
                &plan,
            )?;
            start_runtime(
                &args,
                &environment.home,
                false,
                fallback_path,
                retry_sources,
            )
            .await?
        }
        Err(error) => return Err(error),
    };
    let runtime_duration = runtime_started.elapsed();
    log_runtime_startup(&runtime, runtime_duration, logger);
    let listeners = bind_all(&plan.hosts, plan.port).await?;
    let addresses = listeners
        .iter()
        .map(tokio::net::TcpListener::local_addr)
        .collect::<std::io::Result<Vec<_>>>()?;
    let primary_address = primary_startup_address(&addresses);
    let token = args.auth_enabled().then(access_token);
    let options = http_options(
        &args,
        &plan,
        addresses[0].port(),
        token.clone(),
        enabled_agents,
    );
    let router = router(&runtime, &pricing_controller, saved, options, hub_enabled);
    let listening = listening_summary(
        plan.public_origin.as_deref(),
        &addresses,
        args.tls_cert.is_some(),
    );
    let startup = startup_url(
        plan,
        primary_address,
        args.tls_cert.is_some(),
        token.as_deref(),
    )?;
    announce(
        &args,
        &environment.home,
        &listening,
        &startup,
        logger,
        started,
        runtime_duration,
    )
    .await?;
    serve(args, listeners, router, runtime, pricing_controller, logger).await
}

fn parse_args() -> Result<options::Args> {
    let raw: Vec<_> = std::env::args_os()
        .map(|arg| if arg == "-v" { "--version".into() } else { arg })
        .collect();
    match options::Args::try_parse_from(raw) {
        Ok(args) => {
            args.validate_auth()?;
            Ok(args)
        }
        Err(error) => {
            let code = if matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                0
            } else {
                1
            };
            error.print()?;
            std::process::exit(code);
        }
    }
}

fn start_logging(
    args: &options::Args,
    plan: &options::Plan,
    migration_warnings: Vec<String>,
    started: Instant,
) -> Result<&'static AppLogger> {
    let logger = logging::initialize()?;
    for warning in migration_warnings {
        logger.warn(
            "migration.retained",
            &serde_json::json!({"message": warning}),
        );
    }
    logger.info("cli.start",&serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"host":args.host,"json":args.json,"trace":args.trace,"log_path":logger.path()}));
    logger.info(
        "perf.startup.prepare",
        &serde_json::json!({"duration_ms": started.elapsed().as_secs_f64() * 1000.0}),
    );
    logger.debug(
        "cli.options",
        &serde_json::json!({"cache":args.cache&&!args.no_cache,"days":plan.days}),
    );
    Ok(logger)
}

fn load_pricing(
    home: &Path,
    overrides: Vec<codesesh_core::state::ModelPriceOverrideRecord>,
    logger: &AppLogger,
) -> Result<(PricingController, Arc<Pricing>)> {
    let pricing_started = Instant::now();
    let pricing_controller = PricingController::load_with_overrides(home, overrides);
    let pricing = Arc::new(pricing_controller.snapshot()?.pricing);
    logger.info(
        "perf.startup.pricing",
        &serde_json::json!({"duration_ms": pricing_started.elapsed().as_secs_f64() * 1000.0}),
    );
    Ok((pricing_controller, pricing))
}

async fn prepare_cache(
    args: &options::Args,
    home: &Path,
    hub_enabled: bool,
    logger: &AppLogger,
) -> Result<(PathBuf, Option<cache_open::TemporaryDirectory>, bool)> {
    let persistent = codesesh_core::app_paths::root(home).join("codesesh.db");
    if args.clear_cache {
        for suffix in ["", "-wal", "-shm"] {
            let path = PathBuf::from(format!("{}{suffix}", persistent.to_string_lossy()));
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        eprintln!("Cache cleared.");
    }
    let temporary =
        (!args.cache || args.no_cache).then(|| cache_open::TemporaryDirectory::new("codesesh"));
    let cache_path = temporary
        .as_ref()
        .map(|dir| dir.path().join("codesesh.db"))
        .unwrap_or(persistent);
    let database_started = Instant::now();
    let json_mode = args.json;
    let (cache_path, fallback_cleanup, fast_checked) =
        tokio::task::spawn_blocking(move || -> Result<_> {
            // When the DB already exists at current schema and is writable, let Runtime's SQLite writer
            // perform the single Cache::open instead of opening and closing it twice on boot.
            if !json_mode
                && cache_path.exists()
                && codesesh_core::storage::Cache::open_read_only(&cache_path).is_ok()
                && std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&cache_path)
                    .is_ok()
            {
                return Ok((cache_path, None, true));
            }
            if hub_enabled {
                cache_open::open(&cache_path)?;
                Ok((cache_path, None, false))
            } else {
                let (path, cleanup) = cache_open::choose(&cache_path)?;
                Ok((path, cleanup, false))
            }
        })
        .await??;
    logger.info(
        "perf.startup.database",
        &serde_json::json!({"duration_ms": database_started.elapsed().as_secs_f64() * 1000.0}),
    );
    Ok((cache_path, fallback_cleanup.or(temporary), fast_checked))
}

async fn resume_local_source(
    home: &Path,
    cache_path: &Path,
    pricing: &Arc<Pricing>,
) -> Result<String> {
    let home = home.to_owned();
    let path = cache_path.to_owned();
    let pricing = pricing.clone();
    tokio::task::spawn_blocking(move || -> Result<String> {
        let root = codesesh_core::app_paths::root(&home);
        if root.join("worker.db").exists() && root.join("hub-identity").exists() {
            let mut worker = codesesh_core::sync::WorkerStore::open(&root.join("worker.db"))?;
            let mut cache = codesesh_core::storage::Cache::open(Some(&path))?;
            if let Some(node) =
                cache.resume_local_worker(&mut worker, &node_identity::hub_id(&home)?, &pricing)?
            {
                eprintln!("Continuing this machine's existing Worker source: {node}");
                return Ok(node);
            }
        }
        Ok(codesesh_core::model::local_source_node_id())
    })
    .await?
}

async fn run_json(
    args: options::Args,
    plan: options::Plan,
    sources: Vec<AgentSource>,
    pricing: Arc<Pricing>,
    cache_path: PathBuf,
    local_source: String,
    logger: &AppLogger,
) -> Result<()> {
    let scan_options = ScanOptions {
        agents: plan.agents,
        cwd: plan.cwd,
        from: plan.from,
        to: plan.to,
        days: None,
        now: None,
    };
    let (result, report, scan_duration) = tokio::task::spawn_blocking(move || {
        let scan_started = Instant::now();
        let mut report = args.trace.then(trace::Report::default);
        let result = discovery::json_scan::run(
            &sources,
            &scan_options,
            &pricing,
            &cache_path,
            &local_source,
            |name, duration| {
                if let Some(report) = &mut report {
                    report.record(name, duration);
                }
            },
        );
        (result, report, scan_started.elapsed())
    })
    .await?;
    if let Some(report) = report {
        report.print("scanSessions", scan_duration);
    }
    let result = result?;
    println!("{}", serde_json::to_string(&result)?);
    logger.info(
        "cli.json_output",
        &serde_json::json!({"session_count":result.sessions.len()}),
    );
    Ok(())
}

fn enabled_agents(sources: &[AgentSource], agents: &[String], hub_enabled: bool) -> Vec<String> {
    if hub_enabled {
        codesesh_core::agents::catalog(0)
            .into_iter()
            .map(|agent| agent.name)
            .filter(|name| {
                agents.is_empty() || agents.iter().any(|agent| agent.eq_ignore_ascii_case(name))
            })
            .collect()
    } else {
        sources.iter().map(|source| source.agent.clone()).collect()
    }
}

fn runtime_sources(
    sources: Vec<AgentSource>,
    cache_path: &Path,
    pricing_controller: &PricingController,
    local_source: &str,
    plan: &options::Plan,
) -> Result<Vec<runtime::AgentSource>> {
    sources
        .into_iter()
        .map(|source| {
            AgentScanner::with_pricing_controller(
                source,
                cache_path.to_owned(),
                pricing_controller.clone(),
            )
            .map(|scanner| {
                scanner
                    .with_source_node(local_source)
                    .with_startup_window(plan.from, plan.to)
                    .with_target_session(plan.session.as_ref().map(|(agent, id)| {
                        codesesh_core::model::SessionReference {
                            source_node_id: codesesh_core::model::local_source_node_id(),
                            agent_name: agent.clone(),
                            session_id: id.clone(),
                        }
                    }))
                    .into_runtime_source()
            })
        })
        .collect()
}

async fn start_runtime(
    args: &options::Args,
    home: &Path,
    hub_enabled: bool,
    cache_path: PathBuf,
    sources: Vec<runtime::AgentSource>,
) -> Result<Runtime> {
    if !hub_enabled {
        return Runtime::start(cache_path, sources, 8).await;
    }
    let runtime = Runtime::start_hub(cache_path, sources, 8).await?;
    let hub_id = node_identity::hub_id(home)?;
    let local_key = node_identity::local_worker_key(home)?;
    let recover = matches!(
        args.command,
        Some(options::Role::Hub {
            recover_data: true,
            ..
        })
    );
    runtime
        .hub_control(move |cache| {
            cache.initialize_hub(&hub_id)?;
            cache.clear_worker_leases()?;
            cache.configure_local_worker(&local_key)?;
            if recover {
                cache.rotate_data_epoch()?;
            }
            Ok(())
        })
        .await?;
    Ok(runtime)
}

fn log_runtime_startup(runtime: &Runtime, duration: Duration, logger: &'static AppLogger) {
    let timings = runtime.startup_timings();
    logger.info(
        "perf.startup.runtime",
        &serde_json::json!({
            "duration_ms": duration.as_secs_f64() * 1000.0,
            "cache_open_ms": timings.cache_open.as_secs_f64() * 1000.0,
            "snapshot_ms": timings.snapshot.as_secs_f64() * 1000.0,
            "watch_registration_ms": timings.watch_registration.as_secs_f64() * 1000.0,
            "watch_snapshot_ms": timings.watch_snapshot.as_secs_f64() * 1000.0,
        }),
    );
    let mut scan_status = runtime.statuses();
    let mut scan_shutdown = runtime.shutdown_receiver();
    logger.info("scan.startup.start", &serde_json::json!({}));
    tokio::spawn(async move {
        loop {
            let status = scan_status.borrow_and_update().clone();
            if !status.active {
                for agent in status.agent_statuses.values() {
                    logger.info("scan.startup.agent", &serde_json::json!({
                        "agent": agent.agent_name,
                        "duration_ms": agent.completed_at.zip(agent.started_at).map(|(end, start)| end - start),
                        "session_count": agent.sessions,
                        "failed": agent.error.is_some(),
                        "error": agent.error,
                    }));
                }
                logger.info("scan.startup.done", &serde_json::json!({
                    "duration_ms": status.completed_at.zip(status.started_at).map(|(end, start)| end - start),
                    "failed_agents": status.agent_statuses.values().filter(|agent| agent.error.is_some()).map(|agent| &agent.agent_name).collect::<Vec<_>>(),
                }));
                break;
            }
            tokio::select! {
                result = scan_status.changed() => if result.is_err() { break; },
                _ = scan_shutdown.changed() => break,
            }
        }
    });
}

fn access_token() -> String {
    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

async fn open_user_state(home: &Path, logger: &AppLogger) -> Result<Option<StateStore>> {
    let home = home.to_owned();
    Ok(
        match tokio::task::spawn_blocking(move || StateStore::from_environment(&home)).await? {
            Ok(saved) => Some(saved),
            Err(error) => {
                eprintln!("User state is unavailable: {error:#}");
                logger.warn(
                    "state.open.error",
                    &serde_json::json!({"error":format!("{error:#}")}),
                );
                None
            }
        },
    )
}

fn http_options(
    args: &options::Args,
    plan: &options::Plan,
    port: u16,
    token: Option<String>,
    enabled_agents: Vec<String>,
) -> http::Options {
    http::Options {
        token,
        hosts: plan.hosts.clone(),
        port,
        tls: args.tls_cert.is_some(),
        trust_proxy: args.trust_proxy,
        public_origin: plan.public_origin.clone(),
        loopback_authority: options::all_loopback(&plan.hosts) && !args.remote_access,
        default_from: plan.from,
        default_to: plan.to,
        default_days: plan.days,
        enabled_agents,
        cwd: plan.cwd.clone(),
    }
}

fn router(
    runtime: &Runtime,
    pricing_controller: &PricingController,
    saved: Option<StateStore>,
    options: http::Options,
    hub_enabled: bool,
) -> axum::Router {
    let state = http::State::new(runtime.clone(), pricing_controller.clone(), saved, options);
    let state = Arc::new(if hub_enabled { state.with_hub() } else { state });
    http::spawn_page_expiry(&state);
    http::router(state)
}

fn startup_url(
    plan: options::Plan,
    address: Option<SocketAddr>,
    tls: bool,
    token: Option<&str>,
) -> Result<url::Url> {
    let origin = plan
        .public_origin
        .or_else(|| {
            address.map(|address| format!("{}://{address}", if tls { "https" } else { "http" }))
        })
        .context(
            "At least one non-scoped bind address (such as 127.0.0.1) or --public-url is required for the browser console.",
        )?;
    let mut startup = url::Url::parse(&origin)?;
    if let Some((agent, id)) = plan.session {
        startup
            .path_segments_mut()
            .map_err(|_| anyhow::anyhow!("invalid startup URL"))?
            .extend([agent.to_lowercase().as_str(), &id]);
    }
    if let Some(token) = token {
        startup.query_pairs_mut().append_pair("access_token", token);
    }
    Ok(startup)
}

async fn announce(
    args: &options::Args,
    home: &Path,
    listening: &str,
    startup: &url::Url,
    logger: &AppLogger,
    started: Instant,
    runtime_duration: Duration,
) -> Result<()> {
    let mut advertised = startup.clone();
    advertised.set_path("/");
    if args.trace {
        let mut report = trace::Report::default();
        report.record("runtime.initialize", runtime_duration);
        report.print("startup", started.elapsed());
    }
    logger.info(
        "perf.startup",
        &serde_json::json!({"duration_ms":started.elapsed().as_secs_f64()*1000.0}),
    );
    if args.remote_access && args.no_auth {
        eprintln!("{}", options::NO_AUTH_REMOTE_WARNING);
        logger.warn(
            "http.auth.disabled",
            &serde_json::json!({"remote_access": true}),
        );
    }
    println!("{advertised}");
    logger.flush()?;
    service::report(
        service::Phase::Ready,
        &format!("Hub listening at {listening}"),
        None,
        Some(startup.as_str()),
    );
    if (!args.no_open || service::take_open_request(home))
        && let Err(error) = open_browser(startup.as_str()).await
    {
        eprintln!("Unable to open browser: {error:#}. Open the URL printed above.");
    }
    Ok(())
}

fn primary_startup_address(addresses: &[SocketAddr]) -> Option<SocketAddr> {
    addresses
        .iter()
        .copied()
        .find(|addr| !matches!(addr, SocketAddr::V6(v6) if v6.scope_id() != 0))
}

fn listening_summary(public_origin: Option<&str>, addresses: &[SocketAddr], tls: bool) -> String {
    if let Some(origin) = public_origin {
        return origin.to_owned();
    }
    let scheme = if tls { "https" } else { "http" };
    addresses
        .iter()
        .map(|address| format!("{scheme}://{address}"))
        .collect::<Vec<_>>()
        .join(", ")
}

async fn serve(
    args: options::Args,
    listeners: Vec<tokio::net::TcpListener>,
    router: axum::Router,
    runtime: Runtime,
    pricing_controller: PricingController,
    logger: &'static AppLogger,
) -> Result<()> {
    let signals = match ShutdownSignals::install() {
        Ok(signals) => signals,
        Err(error) => {
            let _ = runtime.shutdown().await;
            return Err(error);
        }
    };
    let pricing_task = pricing_refresh::spawn(
        pricing_controller,
        runtime.clone(),
        logger.clone(),
        codesesh_core::pricing::MODELS_DEV_URL,
    );
    let result = if let (Some(cert), Some(key)) = (args.tls_cert, args.tls_key) {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let config = axum_server::tls_rustls::RustlsConfig::from_pem_file(cert, key)
            .await
            .context("Unable to read the TLS certificate or key")?;
        let mut handles = Vec::with_capacity(listeners.len());
        let mut std_listeners = Vec::with_capacity(listeners.len());
        for listener in listeners {
            handles.push(axum_server::Handle::new());
            std_listeners.push(listener.into_std()?);
        }
        let stop_handles = handles.clone();
        let abort_handles = handles.clone();
        let stopping_runtime = runtime.clone();
        let signal_task = tokio::spawn(async move {
            signals.wait().await;
            if let Err(error) = stopping_runtime.shutdown().await {
                eprintln!("Shutdown failed: {error:#}");
            }
            for handle in stop_handles {
                handle.graceful_shutdown(Some(Duration::from_secs(5)));
            }
        });
        let mut servers = tokio::task::JoinSet::new();
        for (listener, handle) in std_listeners.into_iter().zip(handles) {
            let app = router.clone();
            let tls_config = config.clone();
            servers.spawn(async move {
                axum_server::from_tcp_rustls(listener, tls_config)?
                    .handle(handle)
                    .serve(app.into_make_service())
                    .await
            });
        }
        let mut serve_result = Ok(());
        while let Some(joined) = servers.join_next().await {
            let outcome = match joined {
                Ok(result) => result,
                Err(error) => Err(std::io::Error::other(error.to_string())),
            };
            if let Err(error) = outcome
                && serve_result.is_ok()
            {
                serve_result = Err(error);
                for handle in &abort_handles {
                    handle.graceful_shutdown(Some(Duration::from_secs(5)));
                }
            }
        }
        signal_task.abort();
        serve_result
    } else {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let signal_tx = shutdown_tx.clone();
        let stopping_runtime = runtime.clone();
        let signal_task = tokio::spawn(async move {
            signals.wait().await;
            if let Err(error) = stopping_runtime.shutdown().await {
                eprintln!("Shutdown failed: {error:#}");
            }
            let _ = signal_tx.send(true);
        });
        let mut servers = tokio::task::JoinSet::new();
        for listener in listeners {
            let app = router.clone();
            let mut rx = shutdown_rx.clone();
            servers.spawn(async move {
                axum::serve(listener, app)
                    .with_graceful_shutdown(async move {
                        let _ = rx.wait_for(|&stopped| stopped).await;
                    })
                    .await
            });
        }
        let mut serve_result = Ok(());
        while let Some(joined) = servers.join_next().await {
            let outcome = match joined {
                Ok(result) => result,
                Err(error) => Err(std::io::Error::other(error.to_string())),
            };
            if let Err(error) = outcome
                && serve_result.is_ok()
            {
                serve_result = Err(error);
                let _ = shutdown_tx.send(true);
            }
        }
        signal_task.abort();
        serve_result
    };
    pricing_task.abort();
    runtime.shutdown().await?;
    logger.info("cli.shutdown", &serde_json::json!({"phase":"server"}));
    result?;
    Ok(())
}

struct BindTarget {
    host: String,
    addresses: Vec<SocketAddr>,
    explicit_ip: bool,
}

#[derive(Debug)]
struct BindAttemptError {
    host: String,
    addr: SocketAddr,
    error: std::io::Error,
}

async fn resolve_bind_targets(hosts: &[String]) -> Result<Vec<BindTarget>> {
    let mut targets = Vec::with_capacity(hosts.len());
    for host in hosts {
        if let Ok(ip) = host.parse::<IpAddr>() {
            targets.push(BindTarget {
                host: host.clone(),
                addresses: vec![SocketAddr::new(ip, 0)],
                explicit_ip: true,
            });
            continue;
        }
        let resolved = tokio::net::lookup_host((host.as_str(), 0))
            .await
            .with_context(|| format!("Unable to resolve --host '{host}'"))?;
        let mut addresses = Vec::new();
        for mut addr in resolved {
            addr.set_port(0);
            if !addresses.contains(&addr) {
                addresses.push(addr);
            }
        }
        anyhow::ensure!(!addresses.is_empty(), "Unable to resolve --host '{host}'");
        targets.push(BindTarget {
            host: host.clone(),
            addresses,
            explicit_ip: false,
        });
    }
    Ok(targets)
}

async fn bind_on_port(
    targets: &[BindTarget],
    port: u16,
) -> std::result::Result<Vec<tokio::net::TcpListener>, BindAttemptError> {
    let mut active_port = port;
    let mut bound_addrs = HashSet::new();
    let mut listeners = Vec::new();
    for target in targets {
        let mut target_bound = false;
        let mut first_error: Option<(SocketAddr, std::io::Error)> = None;
        for &base_addr in &target.addresses {
            if bound_addrs.contains(&base_addr) {
                target_bound = true;
                continue;
            }
            let mut addr = base_addr;
            addr.set_port(active_port);
            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    if active_port == 0 {
                        match listener.local_addr() {
                            Ok(local) => active_port = local.port(),
                            Err(error) => {
                                return Err(BindAttemptError {
                                    host: target.host.clone(),
                                    addr,
                                    error,
                                });
                            }
                        }
                    }
                    bound_addrs.insert(base_addr);
                    listeners.push(listener);
                    target_bound = true;
                }
                Err(error) if target.explicit_ip => {
                    return Err(BindAttemptError {
                        host: target.host.clone(),
                        addr,
                        error,
                    });
                }
                Err(error) => {
                    let is_addr_in_use = error.kind() == std::io::ErrorKind::AddrInUse;
                    let replace = first_error.as_ref().is_none_or(|(_, prev)| {
                        is_addr_in_use && prev.kind() != std::io::ErrorKind::AddrInUse
                    });
                    if replace {
                        first_error = Some((addr, error));
                    }
                }
            }
        }
        if !target_bound {
            let (addr, error) = first_error.expect("resolved target must have at least one IP");
            return Err(BindAttemptError {
                host: target.host.clone(),
                addr,
                error,
            });
        }
    }
    Ok(listeners)
}

async fn bind_all(hosts: &[String], port: Option<u16>) -> Result<Vec<tokio::net::TcpListener>> {
    let targets = resolve_bind_targets(hosts).await?;
    if port == Some(0) {
        for attempt in 0..5 {
            match bind_on_port(&targets, 0).await {
                Ok(listeners) => return Ok(listeners),
                Err(err) if err.error.kind() == std::io::ErrorKind::AddrInUse && attempt < 4 => {}
                Err(err) => {
                    return Err(err.error).with_context(|| {
                        format!("Unable to bind --host '{}' ({})", err.host, err.addr)
                    });
                }
            }
        }
        unreachable!()
    }
    let first = port.unwrap_or(4521);
    for offset in 0..=if port.is_none() { 20 } else { 0 } {
        match bind_on_port(&targets, first + offset).await {
            Ok(listeners) => return Ok(listeners),
            Err(err)
                if err.error.kind() == std::io::ErrorKind::AddrInUse
                    && port.is_none()
                    && offset < 20 => {}
            Err(err) => {
                return Err(err.error).with_context(|| {
                    format!("Unable to bind --host '{}' ({})", err.host, err.addr)
                });
            }
        }
    }
    unreachable!()
}
async fn open_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = tokio::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = tokio::process::Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = tokio::process::Command::new("xdg-open");
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        command.arg(url).kill_on_drop(true).output(),
    )
    .await
    .context("Browser launcher timed out")??;
    anyhow::ensure!(
        output.status.success(),
        "Browser launcher failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}
pub(crate) struct ShutdownSignals {
    #[cfg(unix)]
    term: tokio::signal::unix::Signal,
    #[cfg(unix)]
    hup: tokio::signal::unix::Signal,
}

impl ShutdownSignals {
    pub(crate) fn install() -> Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let term =
                signal(SignalKind::terminate()).context("Unable to install SIGTERM handler")?;
            let hup = signal(SignalKind::hangup()).context("Unable to install SIGHUP handler")?;
            Ok(Self { term, hup })
        }
        #[cfg(not(unix))]
        {
            Ok(Self {})
        }
    }

    pub(crate) async fn wait(#[allow(unused_mut)] mut self) {
        #[cfg(unix)]
        {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {},
                _ = self.term.recv() => {},
                _ = self.hup.recv() => {},
                _ = service::shutdown_requested() => {},
            }
        }
        #[cfg(not(unix))]
        {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {},
                _ = service::shutdown_requested() => {},
            }
        }
    }
}

#[cfg(test)]
mod bind_tests {
    use super::*;

    #[tokio::test]
    async fn bind_all_deduplicates_ips_and_shares_one_port() {
        let hosts = if tokio::net::TcpListener::bind("[::1]:0").await.is_ok() {
            vec![
                "127.0.0.1".to_owned(),
                "::1".to_owned(),
                "localhost".to_owned(),
            ]
        } else {
            vec!["127.0.0.1".to_owned(), "localhost".to_owned()]
        };
        let listeners = bind_all(&hosts, Some(0)).await.unwrap();
        let addresses: Vec<SocketAddr> = listeners
            .iter()
            .map(|listener| listener.local_addr().unwrap())
            .collect();
        assert!(!addresses.is_empty());
        let port = addresses[0].port();
        assert_ne!(port, 0);
        assert!(addresses.iter().all(|addr| addr.port() == port));
        let unique: HashSet<IpAddr> = addresses.iter().map(SocketAddr::ip).collect();
        assert_eq!(unique.len(), addresses.len());
        assert!(unique.contains(&IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)));
        if hosts.iter().any(|host| host == "::1") {
            assert!(unique.contains(&IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)));
        }
    }

    #[tokio::test]
    async fn bind_all_falls_back_to_available_resolved_address_on_fixed_port() {
        let Ok(occupied_v6) = tokio::net::TcpListener::bind("[::1]:0").await else {
            return;
        };
        let port = occupied_v6.local_addr().unwrap().port();
        if tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .is_err()
        {
            return;
        }
        let listeners = bind_all(&["localhost".to_owned()], Some(port))
            .await
            .unwrap();
        let addresses: Vec<SocketAddr> = listeners
            .iter()
            .map(|listener| listener.local_addr().unwrap())
            .collect();
        assert_eq!(addresses, vec![SocketAddr::from(([127, 0, 0, 1], port))]);
        drop(occupied_v6);
    }

    #[tokio::test]
    async fn bind_all_preserves_ipv6_scope_id() {
        let Ok(probe) = tokio::net::TcpListener::bind(("fe80::1%lo0", 0)).await else {
            return;
        };
        let expected_scope = match probe.local_addr().unwrap() {
            SocketAddr::V6(addr) => addr.scope_id(),
            SocketAddr::V4(_) => return,
        };
        drop(probe);
        let listeners = bind_all(&["fe80::1%lo0".to_owned(), "127.0.0.1".to_owned()], Some(0))
            .await
            .unwrap();
        let addresses: Vec<SocketAddr> = listeners
            .iter()
            .map(|listener| listener.local_addr().unwrap())
            .collect();
        assert_eq!(addresses.len(), 2);
        assert_eq!(addresses[0].port(), addresses[1].port());
        assert!(
            addresses.iter().any(|addr| {
                matches!(addr, SocketAddr::V6(v6) if v6.scope_id() == expected_scope)
            })
        );
        let primary = primary_startup_address(&addresses);
        assert_eq!(
            primary,
            Some(SocketAddr::from(([127, 0, 0, 1], addresses[0].port())))
        );
        let args = options::Args::parse_from([
            "codesesh",
            "hub",
            "--host",
            "[fe80::1%lo0],127.0.0.1",
            "--remote-access",
        ]);
        let startup = startup_url(args.plan().unwrap(), primary, false, Some("tok")).unwrap();
        assert_eq!(startup.host_str(), Some("127.0.0.1"));

        let scoped_only = addresses
            .iter()
            .copied()
            .find(|addr| matches!(addr, SocketAddr::V6(v6) if v6.scope_id() == expected_scope))
            .unwrap();
        let scoped_args = options::Args::parse_from([
            "codesesh",
            "hub",
            "--host",
            "fe80::1%lo0",
            "--remote-access",
        ]);
        assert!(
            startup_url(
                scoped_args.plan().unwrap(),
                primary_startup_address(&[scoped_only]),
                false,
                Some("tok"),
            )
            .is_err()
        );
        assert!(
            listening_summary(None, &[scoped_only], false).contains(&format!("%{expected_scope}"))
        );
    }

    #[tokio::test]
    async fn bind_on_port_prefers_addr_in_use_when_earlier_hostname_address_is_unavailable() {
        let occupied = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = occupied.local_addr().unwrap().port();
        let target = BindTarget {
            host: "example.local".to_owned(),
            addresses: vec![
                // RFC 5737 documentation IP cannot be bound locally; simulates an unavailable address before a busy one.
                SocketAddr::from(([192, 0, 2, 1], 0)),
                SocketAddr::from(([127, 0, 0, 1], 0)),
            ],
            explicit_ip: false,
        };
        let err = bind_on_port(&[target], port).await.unwrap_err();
        assert_eq!(err.error.kind(), std::io::ErrorKind::AddrInUse);
        drop(occupied);
    }

    #[tokio::test]
    async fn bind_on_port_keeps_same_port_when_alternate_hostname_address_is_free() {
        let Ok(occupied_v4) = tokio::net::TcpListener::bind("127.0.0.1:0").await else {
            return;
        };
        let port = occupied_v4.local_addr().unwrap().port();
        if tokio::net::TcpListener::bind(("::1", port)).await.is_err() {
            return;
        }
        let targets = resolve_bind_targets(&["localhost".to_owned()])
            .await
            .unwrap();
        let listeners = bind_on_port(&targets, port).await.unwrap();
        let addresses: Vec<SocketAddr> = listeners
            .iter()
            .map(|listener| listener.local_addr().unwrap())
            .collect();
        assert_eq!(
            addresses,
            vec![SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port))]
        );
        drop(occupied_v4);
    }

    #[test]
    fn space_efficient_allocator_applies_only_to_long_lived_modes() {
        for long_lived in [
            vec!["codesesh"],
            vec!["codesesh", "--port", "4521"],
            vec!["codesesh", "hub"],
            vec!["codesesh", "worker", "--hub", "http://127.0.0.1:4521"],
            vec!["codesesh", "--service-run", "hub"],
            vec!["codesesh", "--service-run", "worker"],
            vec!["codesesh", "mcp"],
        ] {
            let args = options::Args::parse_from(&long_lived);
            assert!(
                needs_space_efficient_allocator(&args),
                "expected long-lived re-exec for {long_lived:?}"
            );
        }

        for short_lived in [
            vec!["codesesh", "--json"],
            vec!["codesesh", "search", "needle"],
            vec!["codesesh", "show", "codex://abc"],
            vec!["codesesh", "usage", "--days", "1"],
            vec!["codesesh", "hub", "status"],
            vec!["codesesh", "hub", "stop"],
            vec!["codesesh", "hub", "start"],
            vec!["codesesh", "worker", "status"],
            vec!["codesesh", "worker", "stop"],
        ] {
            let args = options::Args::parse_from(&short_lived);
            assert!(
                !needs_space_efficient_allocator(&args),
                "expected no re-exec for short-lived command {short_lived:?}"
            );
        }
    }
}
