use anyhow::{Context, Result, bail};
use chrono::{Days, Local, NaiveDate, NaiveDateTime, TimeZone};
use clap::Parser;
use std::{
    net::{Ipv4Addr, Ipv6Addr},
    path::PathBuf,
};

pub const NO_AUTH_REMOTE_WARNING: &str = "Warning: API access token authentication is disabled with --remote-access (--no-auth). Only expose this server on a trusted private network (such as Tailscale) or behind an authenticating proxy.";

#[derive(Parser, Clone, serde::Serialize, serde::Deserialize)]
#[command(
    name = "codesesh",
    args_override_self = true,
    version,
    about = "Discover, aggregate, and visualize AI coding agent sessions"
)]
pub struct Args {
    #[command(subcommand)]
    pub command: Option<Role>,
    #[arg(long, hide = true)]
    pub service_run: Option<crate::service::ServiceRole>,
    #[arg(long, global = true)]
    pub watch: bool,
    #[arg(global = true, short = 'j', long)]
    pub json: bool,
    #[arg(global = true, short = 'a', long)]
    pub agent: Option<String>,
    #[arg(global = true, short = 'd', long, default_missing_value = "", num_args = 0..=1, allow_negative_numbers = true)]
    #[serde(default)]
    pub days: Option<String>,
    #[arg(global = true, short = 'p', long, allow_negative_numbers = true)]
    pub port: Option<String>,
    #[arg(global = true, long, default_value = "127.0.0.1")]
    pub host: String,
    #[arg(global = true, long)]
    pub remote_access: bool,
    /// Require an API access token for local access; remote access requires one unless --no-auth is set.
    #[arg(global = true, long)]
    #[serde(default)]
    pub auth: bool,
    /// Disable API access token authentication, including with --remote-access.
    #[arg(global = true, long, conflicts_with = "auth")]
    #[serde(default)]
    pub no_auth: bool,
    #[arg(global = true, long)]
    pub tls_cert: Option<PathBuf>,
    #[arg(global = true, long)]
    pub tls_key: Option<PathBuf>,
    #[arg(global = true, long)]
    pub trust_proxy: bool,
    #[arg(global = true, long)]
    pub public_url: Option<String>,
    #[arg(global = true, long = "noOpen", alias = "no-open")]
    pub no_open: bool,
    #[arg(global = true, long)]
    pub cwd: Option<String>,
    #[arg(global = true, long)]
    pub from: Option<String>,
    #[arg(global = true, long)]
    pub to: Option<String>,
    #[arg(global = true, short = 's', long)]
    pub session: Option<String>,
    #[arg(global = true, long)]
    pub trace: bool,
    #[arg(global = true, long = "no-cache", overrides_with = "cache")]
    pub no_cache: bool,
    #[arg(global = true, long, default_value="true", default_missing_value="true", num_args=0..=1, action=clap::ArgAction::Set, overrides_with="no_cache")]
    pub cache: bool,
    #[arg(global = true, long)]
    pub clear_cache: bool,
    /// Confirm that older CodeSesh instances have stopped before migrating data.
    #[arg(global = true, long)]
    pub migrate_data: bool,
}

#[derive(clap::Subcommand, Clone, serde::Serialize, serde::Deserialize)]
pub enum Role {
    /// Serve collected history without scanning this machine by default.
    Hub {
        #[arg(value_enum)]
        action: Option<crate::service::Action>,
        /// Rotate the data epoch after restoring a stopped Hub backup.
        #[arg(long)]
        recover_data: bool,
    },
    /// Collect this machine's sessions and upload them to one Hub.
    Worker {
        #[arg(value_enum)]
        action: Option<crate::service::Action>,
        #[arg(long)]
        hub: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        pair_token: Option<String>,
        #[arg(long, conflicts_with = "pair_token")]
        pair_token_stdin: bool,
        #[arg(long, value_enum)]
        history: Option<History>,
    },
    /// Search local sessions without modifying agent history.
    Search {
        /// Search query (full-text, CJK, or qualifiers like file: and cost:).
        query: Vec<String>,
        /// Filter by smart tag (repeatable or comma-separated).
        #[arg(long = "tag", value_delimiter = ',')]
        tags: Vec<String>,
        /// Filter by tool name (repeatable or comma-separated).
        #[arg(long = "tool", value_delimiter = ',')]
        tools: Vec<String>,
        /// Filter by file activity kind (read, edit, write, delete).
        #[arg(long)]
        file_kind: Option<String>,
        /// Maximum number of results to return.
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Show metadata and messages for a session (agent://id or node:agent://id).
    Show {
        /// Session reference (agent://session-id or source_node_id:agent://session-id).
        reference: String,
        /// Number of messages to skip.
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Maximum number of messages to return.
        #[arg(long)]
        limit: Option<usize>,
        /// Filter messages by role.
        #[arg(long, value_enum)]
        role: Option<ShowRole>,
        /// Omit tool call parts from output.
        #[arg(long)]
        no_tools: bool,
    },
    /// Run a local read-only stdio MCP server (JSON-RPC 2.0 over stdin/stdout).
    Mcp,
}

impl Role {
    pub fn is_distributed(&self) -> bool {
        matches!(self, Self::Hub { .. } | Self::Worker { .. })
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize, serde::Deserialize,
)]
pub enum ShowRole {
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Copy, clap::ValueEnum, serde::Serialize, serde::Deserialize)]
pub enum History {
    Import,
    Ignore,
}

pub struct Plan {
    pub hosts: Vec<String>,
    pub port: Option<u16>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub days: Option<u32>,
    pub cwd: Option<String>,
    pub agents: Vec<String>,
    pub session: Option<(String, String)>,
    pub public_origin: Option<String>,
}

pub fn normalize_host(host: &str) -> &str {
    let trimmed = host.trim();
    trimmed
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .filter(|value| {
            value
                .split_once('%')
                .map_or(*value, |(ip, _)| ip)
                .parse::<Ipv6Addr>()
                .is_ok()
        })
        .unwrap_or(trimmed)
}

pub fn parse_hosts(raw: &str) -> Result<Vec<String>> {
    if raw.trim().is_empty() {
        bail!("--host must specify at least one address or hostname.");
    }
    let mut hosts = Vec::new();
    for entry in raw.split(',') {
        let normalized = normalize_host(entry);
        if normalized.is_empty() {
            bail!("--host contains an empty entry: {raw}");
        }
        if !hosts
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(normalized))
        {
            hosts.push(normalized.to_owned());
        }
    }
    Ok(hosts)
}

pub fn loopback(host: &str) -> bool {
    let host = normalize_host(host);
    host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

pub fn all_loopback(hosts: &[String]) -> bool {
    !hosts.is_empty() && hosts.iter().all(|host| loopback(host))
}

impl Args {
    pub fn validate_auth(&self) -> Result<()> {
        if self.auth && self.no_auth {
            bail!("--auth and --no-auth cannot be used together.");
        }
        Ok(())
    }

    pub fn auth_enabled(&self) -> bool {
        self.auth || (self.remote_access && !self.no_auth)
    }

    pub fn plan(&self) -> Result<Plan> {
        self.validate_auth()?;
        if matches!(&self.command, Some(Role::Worker { hub: None, .. })) {
            bail!("Worker requires --hub for its initial configuration");
        }
        if self.watch {
            bail!("--watch is only supported with hub/worker status");
        }

        if self.command.as_ref().is_some_and(Role::is_distributed)
            && (self.json || self.no_cache || !self.cache || self.clear_cache)
        {
            bail!(
                "Hub/Worker requires persistent state and does not support --json, --no-cache, --cache=false, or --clear-cache."
            );
        }
        if self.tls_cert.is_some() != self.tls_key.is_some() {
            bail!("TLS requires both --tls-cert and --tls-key.");
        }
        let hosts = parse_hosts(&self.host)?;
        let hosts_are_loopback = all_loopback(&hosts);
        if self.tls_cert.is_some() && self.trust_proxy {
            bail!(
                "Use either --tls-cert/--tls-key or --trust-proxy, not both: only one of them terminates TLS."
            );
        }
        if self.trust_proxy && !hosts_are_loopback {
            bail!(
                "--trust-proxy requires a loopback --host so clients cannot reach the HTTP backend directly."
            );
        }
        if let (Some(cert), Some(key)) = (&self.tls_cert, &self.tls_key) {
            for path in [cert, key] {
                std::fs::read(path).with_context(|| "Unable to read the TLS certificate or key")?;
            }
        }
        let public_origin = if self.trust_proxy {
            let value = self
                .public_url
                .as_deref()
                .filter(|value| !value.is_empty())
                .context(
                    "--trust-proxy requires an HTTPS --public-url for browser startup links.",
                )?;
            let url =
                url::Url::parse(value).context("--public-url must be a valid HTTPS origin.")?;
            if url.scheme() != "https"
                || !url.username().is_empty()
                || url.password().is_some()
                || url.path() != "/"
                || url.query().is_some()
                || url.fragment().is_some()
            {
                bail!(
                    "--public-url must be an HTTPS origin without credentials, path, query, or fragment."
                );
            }
            Some(url.origin().ascii_serialization())
        } else {
            if self
                .public_url
                .as_ref()
                .is_some_and(|value| !value.is_empty())
            {
                bail!("--public-url requires --trust-proxy.");
            }
            None
        };
        if (!hosts_are_loopback || self.trust_proxy || self.tls_cert.is_some())
            && !self.remote_access
        {
            bail!(
                "Refusing to expose CodeSesh on {} without explicit remote access. Add --remote-access to continue.",
                self.host
            );
        }
        let from = parse_date(self.from.as_deref(), false)?;
        let to = parse_date(self.to.as_deref(), true)?;
        if from.zip(to).is_some_and(|(from, to)| from > to) {
            bail!("Invalid time window: from must not be after to");
        }
        let mut days = if from.is_some() {
            None
        } else {
            parse_days(self.days.as_deref().unwrap_or("7"))
        };
        let from = from.or_else(|| {
            calendar_window_start(
                days,
                to.unwrap_or_else(|| chrono::Utc::now().timestamp_millis() as f64),
            )
        });
        if from.is_none() && days.is_some_and(|days| days > 0) {
            days = None;
        }
        let session = self
            .session
            .as_deref()
            .filter(|session| !session.is_empty())
            .map(|session| {
                let (agent, id) = session
                    .split_once("://")
                    .filter(|(agent, id)| {
                        !agent.is_empty()
                            && agent.bytes().all(|c| c.is_ascii_alphabetic())
                            && !id.is_empty()
                    })
                    .with_context(|| {
                        format!("Invalid session format: {session}. Expected: agent://session-id")
                    })?;
                Ok::<_, anyhow::Error>((agent.to_owned(), id.to_owned()))
            })
            .transpose()?;
        let agents = if let Some((agent, _)) = &session {
            vec![agent.clone()]
        } else {
            self.agent
                .as_deref()
                .filter(|value| !value.is_empty())
                .map(|value| value.split(',').map(|s| s.trim().to_owned()).collect())
                .unwrap_or_default()
        };
        let cwd = self
            .cwd
            .as_ref()
            .filter(|cwd| !cwd.is_empty())
            .map(|cwd| {
                if cwd == "." {
                    std::env::current_dir().map(|path| path.to_string_lossy().into_owned())
                } else {
                    Ok(cwd.clone())
                }
            })
            .transpose()?;
        Ok(Plan {
            hosts,
            port: self
                .port
                .as_deref()
                .map(|value| parse_port(value, self.json))
                .transpose()?,
            from,
            to,
            days,
            cwd,
            agents,
            session,
            public_origin,
        })
    }
}

fn parse_port(value: &str, json_only: bool) -> Result<u16> {
    let value = value.trim_start();
    let negative = value.starts_with('-');
    let digits = value
        .trim_start_matches(['+', '-'])
        .bytes()
        .take_while(u8::is_ascii_digit)
        .collect::<Vec<_>>();
    if digits.is_empty() {
        return Ok(4521);
    }
    let port = std::str::from_utf8(&digits)
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|port| !negative || *port == 0)
        .and_then(|port| u16::try_from(port).ok());
    match port {
        Some(port) => Ok(port),
        None if json_only => Ok(0),
        None => bail!("Port must be an integer between 0 and 65535"),
    }
}

fn parse_days(value: &str) -> Option<u32> {
    let value = value.trim();
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|days| u64::from(*days) * 86_400_000 <= 9_007_199_254_740_991)
}

pub(crate) fn parse_date(value: Option<&str>, end: bool) -> Result<Option<f64>> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() == 10 && value.as_bytes()[4] == b'-' && value.as_bytes()[7] == b'-' {
        let mut date = NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .with_context(|| format!("Invalid date: {value}"))?;
        if end {
            date = date.succ_opt().context("Invalid date")?;
        }
        let timestamp = local_timestamp(date.and_hms_opt(0, 0, 0).unwrap())?;
        return Ok(Some(timestamp - if end { 1.0 } else { 0.0 }));
    }
    if let Ok(timestamp) = chrono::DateTime::parse_from_rfc3339(value) {
        return Ok(Some(timestamp.timestamp_millis() as f64));
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
    ] {
        if let Ok(timestamp) = NaiveDateTime::parse_from_str(value, format) {
            return local_timestamp(timestamp).map(Some);
        }
    }
    bail!("Invalid date: {value}")
}

fn configured_time_zone() -> Option<chrono_tz::Tz> {
    std::env::var("TZ")
        .ok()
        .and_then(|value| value.trim_start_matches(':').parse().ok())
}
fn local_timestamp(date: NaiveDateTime) -> Result<f64> {
    let timestamp = match configured_time_zone() {
        Some(zone) => zone
            .from_local_datetime(&date)
            .earliest()
            .map(|time| time.timestamp_millis()),
        None => Local
            .from_local_datetime(&date)
            .earliest()
            .map(|time| time.timestamp_millis()),
    };
    Ok(timestamp.context("Invalid local date")? as f64)
}
pub(crate) fn calendar_window_start(days: Option<u32>, timestamp: f64) -> Option<f64> {
    let days = days.filter(|days| *days > 0)?;
    let date = match configured_time_zone() {
        Some(zone) => zone
            .timestamp_millis_opt(timestamp as i64)
            .single()?
            .date_naive(),
        None => Local
            .timestamp_millis_opt(timestamp as i64)
            .single()?
            .date_naive(),
    }
    .checked_sub_days(Days::new(u64::from(days - 1)))?;
    local_timestamp(date.and_hms_opt(0, 0, 0)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hosts_supports_multiple_entries_and_rejects_empty_items() {
        assert_eq!(
            parse_hosts("127.0.0.1, 192.168.1.20, my-mac.tailnet.ts.net, [::1], 127.0.0.1")
                .unwrap(),
            vec!["127.0.0.1", "192.168.1.20", "my-mac.tailnet.ts.net", "::1",]
        );
        for invalid in ["", "   ", "127.0.0.1,", ",127.0.0.1", "127.0.0.1, ,::1"] {
            assert!(parse_hosts(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn multi_host_remote_access_and_trust_proxy_boundaries() {
        let loopback_only = Args::parse_from(["codesesh", "hub", "--host", "127.0.0.1,[::1]"]);
        assert_eq!(
            loopback_only.plan().unwrap().hosts,
            vec!["127.0.0.1", "::1"]
        );

        let mixed_without_remote =
            Args::parse_from(["codesesh", "hub", "--host", "127.0.0.1,100.101.2.3"]);
        assert!(mixed_without_remote.plan().is_err());

        let mixed_with_remote = Args::parse_from([
            "codesesh",
            "hub",
            "--host",
            "127.0.0.1,192.168.1.20,my-mac.tailnet.ts.net",
            "--remote-access",
        ]);
        assert_eq!(
            mixed_with_remote.plan().unwrap().hosts,
            vec!["127.0.0.1", "192.168.1.20", "my-mac.tailnet.ts.net"]
        );

        let proxy_with_non_loopback = Args::parse_from([
            "codesesh",
            "hub",
            "--host",
            "127.0.0.1,100.101.2.3",
            "--remote-access",
            "--trust-proxy",
            "--public-url",
            "https://my-mac.tailnet.ts.net",
        ]);
        assert!(proxy_with_non_loopback.plan().is_err());
    }

    #[test]
    fn auth_and_no_auth_boundaries() {
        assert!(!Args::parse_from(["codesesh", "hub"]).auth_enabled());
        assert!(Args::parse_from(["codesesh", "hub", "--auth"]).auth_enabled());
        assert!(Args::parse_from(["codesesh", "hub", "--remote-access"]).auth_enabled());
        assert!(
            !Args::parse_from(["codesesh", "hub", "--remote-access", "--no-auth"]).auth_enabled()
        );
        assert!(!Args::parse_from(["codesesh", "hub", "--no-auth"]).auth_enabled());

        assert!(Args::try_parse_from(["codesesh", "hub", "--auth", "--no-auth"]).is_err());
        let split_flags = Args::parse_from(["codesesh", "--auth", "hub", "restart", "--no-auth"]);
        assert!(split_flags.validate_auth().is_err());
        let mut conflicting = Args::parse_from(["codesesh", "hub", "--auth"]);
        conflicting.no_auth = true;
        assert!(conflicting.plan().is_err());

        let legacy = Args::parse_from(["codesesh", "hub", "--remote-access"]);
        let mut serialized = serde_json::to_value(&legacy).unwrap();
        serialized.as_object_mut().unwrap().remove("no_auth");
        let restored: Args = serde_json::from_value(serialized).unwrap();
        assert!(!restored.no_auth);
        assert!(restored.auth_enabled());
    }

    #[test]
    fn parses_search_show_and_mcp_subcommands_and_preserves_default_days_for_server() {
        let server = Args::parse_from(["codesesh"]);
        assert_eq!(server.days, None);
        assert_eq!(server.plan().unwrap().days, Some(7));

        let server_all_time = Args::parse_from(["codesesh", "--days", "0"]);
        let all_time_plan = server_all_time.plan().unwrap();
        assert_eq!(all_time_plan.days, Some(0));
        assert_eq!(all_time_plan.from, None);

        let search_default = Args::parse_from(["codesesh", "search"]);
        assert_eq!(search_default.days, None);
        assert!(!search_default.json);
        match search_default.command {
            Some(Role::Search {
                query,
                tags,
                tools,
                file_kind,
                limit,
            }) => {
                assert!(query.is_empty());
                assert!(tags.is_empty());
                assert!(tools.is_empty());
                assert_eq!(file_kind, None);
                assert_eq!(limit, 20);
            }
            _ => panic!("expected Search subcommand"),
        }

        let search_full = Args::parse_from([
            "codesesh",
            "search",
            "hello",
            "world",
            "--agent",
            "codex",
            "--cwd",
            "/work/app",
            "--tag",
            "bugfix,testing",
            "--tool",
            "apply_patch",
            "--file-kind",
            "edit",
            "--days",
            "14",
            "--from",
            "2026-01-01",
            "--to",
            "2026-01-31",
            "--limit",
            "5",
            "--json",
        ]);
        assert!(search_full.json);
        assert_eq!(search_full.agent.as_deref(), Some("codex"));
        assert_eq!(search_full.cwd.as_deref(), Some("/work/app"));
        assert_eq!(search_full.days.as_deref(), Some("14"));
        assert_eq!(search_full.from.as_deref(), Some("2026-01-01"));
        assert_eq!(search_full.to.as_deref(), Some("2026-01-31"));
        match search_full.command {
            Some(Role::Search {
                query,
                tags,
                tools,
                file_kind,
                limit,
            }) => {
                assert_eq!(query, vec!["hello", "world"]);
                assert_eq!(tags, vec!["bugfix", "testing"]);
                assert_eq!(tools, vec!["apply_patch"]);
                assert_eq!(file_kind.as_deref(), Some("edit"));
                assert_eq!(limit, 5);
            }
            _ => panic!("expected Search subcommand"),
        }

        let show = Args::parse_from([
            "codesesh",
            "show",
            "worker-1:claudecode://sess-9",
            "--offset",
            "2",
            "--limit",
            "10",
            "--role",
            "assistant",
            "--no-tools",
            "--json",
        ]);
        assert!(show.json);
        match show.command {
            Some(Role::Show {
                reference,
                offset,
                limit,
                role,
                no_tools,
            }) => {
                assert_eq!(reference, "worker-1:claudecode://sess-9");
                assert_eq!(offset, 2);
                assert_eq!(limit, Some(10));
                assert_eq!(role, Some(ShowRole::Assistant));
                assert!(no_tools);
            }
            _ => panic!("expected Show subcommand"),
        }

        let mcp = Args::parse_from(["codesesh", "mcp"]);
        assert!(matches!(mcp.command, Some(Role::Mcp)));
        assert!(!mcp.command.as_ref().unwrap().is_distributed());
    }
}
