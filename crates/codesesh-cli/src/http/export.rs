use super::{State, catalog, error, params::Params, search, sessions, streaming};
use axum::{
    extract::{RawQuery, State as AxumState},
    http::StatusCode,
    response::Response,
};
use chrono::{DateTime, SecondsFormat, Utc};
use codesesh_core::{
    model::{CostSource, SessionHead, SessionReference},
    session_list::SessionFilter,
    wire::DashboardData,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    io::{self, Write},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportFormat {
    Csv,
    Json,
}

impl ExportFormat {
    fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("csv") => Some(Self::Csv),
            Some("json") => Some(Self::Json),
            _ => None,
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Json => "application/json; charset=utf-8",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportDataset {
    Dashboard,
    Sessions,
    Search,
}

impl ExportDataset {
    fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("dashboard") => Some(Self::Dashboard),
            Some("sessions") => Some(Self::Sessions),
            Some("search") => Some(Self::Search),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Dashboard => "dashboard",
            Self::Sessions => "sessions",
            Self::Search => "search",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionExportRowRef<'a> {
    session_id: &'a str,
    source_node_id: &'a str,
    agent_name: &'a str,
    display_title: &'a str,
    title: &'a str,
    project: &'a str,
    project_kind: &'a str,
    project_key: &'a str,
    directory: &'a str,
    time_created: String,
    time_updated: String,
    message_count: usize,
    total_tokens: f64,
    input_tokens: f64,
    output_tokens: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cache_read_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cache_create_tokens: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_source: Option<&'a CostSource>,
    smart_tags: &'a [String],
}

impl<'a> SessionExportRowRef<'a> {
    fn from_head(head: &'a SessionHead, alias: Option<&'a str>) -> Self {
        let display_title = alias
            .filter(|t| !t.trim().is_empty())
            .or_else(|| {
                head.display_title
                    .as_deref()
                    .filter(|t| !t.trim().is_empty())
            })
            .unwrap_or(&head.title);
        // `total_input_tokens` already includes cached tokens, so fallback must not add cache counts again.
        let total_tokens = head
            .stats
            .total_tokens
            .unwrap_or(head.stats.total_input_tokens + head.stats.total_output_tokens)
            .max(0.0);
        let total_cost = (head.stats.total_cost > 0.0 || head.stats.cost_source.is_some())
            .then_some(head.stats.total_cost);
        Self {
            session_id: &head.reference.session_id,
            source_node_id: &head.reference.source_node_id,
            agent_name: &head.reference.agent_name,
            display_title,
            title: &head.title,
            project: &head.project_identity.display_name,
            project_kind: &head.project_identity.kind,
            project_key: &head.project_identity.key,
            directory: &head.directory,
            time_created: format_timestamp_ms(head.time_created),
            time_updated: format_timestamp_ms(head.time_updated),
            message_count: head.stats.message_count,
            total_tokens,
            input_tokens: head.stats.total_input_tokens,
            output_tokens: head.stats.total_output_tokens,
            cache_read_tokens: head.stats.total_cache_read_tokens,
            cache_create_tokens: head.stats.total_cache_create_tokens,
            total_cost,
            cost_source: head.stats.cost_source.as_ref(),
            smart_tags: &head.smart_tags,
        }
    }
}

pub async fn export(AxumState(state): AxumState<Arc<State>>, RawQuery(raw): RawQuery) -> Response {
    let params = Params::new(raw.as_deref());
    let Some(format) = ExportFormat::parse(params.get("format")) else {
        return error(StatusCode::BAD_REQUEST, "format must be one of: csv, json");
    };
    let Some(dataset) = ExportDataset::parse(params.get("dataset")) else {
        return error(
            StatusCode::BAD_REQUEST,
            "dataset must be one of: dashboard, sessions, search",
        );
    };
    let now = Utc::now();
    let filename = format!(
        "codesesh-{}-{}.{}",
        dataset.as_str(),
        now.format("%Y%m%d-%H%M%S"),
        format.extension()
    );
    let exported_at = now.to_rfc3339_opts(SecondsFormat::Millis, true);
    match dataset {
        ExportDataset::Dashboard => {
            let data = match catalog::load_dashboard_data(&state, &params).await {
                Ok(data) => data,
                Err(response) => return response,
            };
            streaming::stream_attachment(format.content_type(), &filename, move |writer| {
                match format {
                    ExportFormat::Csv => write_dashboard_csv(writer, &data),
                    ExportFormat::Json => {
                        serde_json::to_writer(writer, &*data).map_err(io::Error::other)
                    }
                }
            })
        }
        ExportDataset::Sessions => {
            let prepared = match prepare_sessions_export(&state, &params).await {
                Ok(prepared) => prepared,
                Err(response) => return response,
            };
            streaming::stream_attachment(format.content_type(), &filename, move |writer| {
                let mut iter = prepared.items.iter().map(Arc::as_ref).filter(|item| {
                    matches_extra_session_filters(
                        item,
                        prepared.project_name.as_deref(),
                        prepared.cost_min,
                        prepared.cost_max,
                    )
                });
                write_sessions_stream(
                    writer,
                    dataset,
                    format,
                    &exported_at,
                    &mut iter,
                    &prepared.aliases,
                )
            })
        }
        ExportDataset::Search => {
            let spooled = match search::spool_search_for_export(
                &state,
                &params,
                move |writer, iter, aliases| {
                    write_sessions_stream(writer, dataset, format, &exported_at, iter, aliases)
                },
            )
            .await
            {
                Ok(spooled) => spooled,
                Err(response) => return response,
            };
            streaming::stream_spooled_attachment(format.content_type(), &filename, spooled)
        }
    }
}

struct PreparedSessionsExport {
    items: Vec<Arc<SessionHead>>,
    aliases: Arc<HashMap<SessionReference, String>>,
    project_name: Option<String>,
    cost_min: Option<f64>,
    cost_max: Option<f64>,
}

fn matches_extra_session_filters(
    item: &SessionHead,
    project_name: Option<&str>,
    cost_min: Option<f64>,
    cost_max: Option<f64>,
) -> bool {
    if let Some(name) = project_name {
        let matches_name = item
            .project_identity
            .display_name
            .to_lowercase()
            .contains(name)
            || item.directory.to_lowercase().contains(name);
        if !matches_name {
            return false;
        }
    }
    if cost_min.is_some_and(|min| item.stats.total_cost < min) {
        return false;
    }
    if cost_max.is_some_and(|max| item.stats.total_cost > max) {
        return false;
    }
    true
}

async fn prepare_sessions_export(
    state: &State,
    params: &Params,
) -> Result<PreparedSessionsExport, Response> {
    let project = params
        .project()
        .map_err(|e| error(StatusCode::BAD_REQUEST, &e))?;
    let (from, to) = catalog::resolve_window_with_days(params, &state.options)
        .map_err(|e| error(StatusCode::BAD_REQUEST, &e))?;
    let (aliases, _) = state.aliases_with_fingerprint().await;
    let snapshot = state.runtime.snapshot_view();
    let source_node_id = params.optional("sourceNodeId");
    let query_scope = state.scope(source_node_id);
    let cwd = params
        .optional("cwd")
        .filter(|_| project.is_none())
        .map(str::to_owned);
    let filter = SessionFilter {
        agent: params.get("agent"),
        project,
        tag: params.get("tag"),
        query: params.get("q"),
        from,
        to,
    };
    let items = sessions::filter_live_shared(
        state,
        &snapshot,
        &aliases,
        query_scope,
        cwd,
        source_node_id,
        &filter,
    )
    .await?;
    let project_name = params
        .optional("project")
        .filter(|_| project.is_none())
        .map(str::to_lowercase);
    let num = |key| {
        params
            .optional(key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let cost_min = num("costMin");
    let cost_max = num("costMax");
    Ok(PreparedSessionsExport {
        items,
        aliases,
        project_name,
        cost_min,
        cost_max,
    })
}

fn write_sessions_stream<W: Write + ?Sized>(
    writer: &mut W,
    dataset: ExportDataset,
    format: ExportFormat,
    exported_at: &str,
    heads: &mut dyn Iterator<Item = &SessionHead>,
    aliases: &HashMap<SessionReference, String>,
) -> io::Result<()> {
    match format {
        ExportFormat::Csv => write_sessions_csv_stream(writer, heads, aliases),
        ExportFormat::Json => {
            write_sessions_json_stream(writer, dataset, exported_at, heads, aliases)
        }
    }
}

fn write_sessions_json_stream<W: Write + ?Sized>(
    writer: &mut W,
    dataset: ExportDataset,
    exported_at: &str,
    heads: &mut dyn Iterator<Item = &SessionHead>,
    aliases: &HashMap<SessionReference, String>,
) -> io::Result<()> {
    write!(writer, "{{\"dataset\":")?;
    serde_json::to_writer(&mut *writer, dataset.as_str()).map_err(io::Error::other)?;
    write!(writer, ",\"exportedAt\":")?;
    serde_json::to_writer(&mut *writer, exported_at).map_err(io::Error::other)?;
    writer.write_all(b",\"sessions\":[")?;
    let mut count = 0usize;
    for head in heads {
        if count > 0 {
            writer.write_all(b",")?;
        }
        let alias = aliases.get(&head.reference).map(String::as_str);
        let row = SessionExportRowRef::from_head(head, alias);
        serde_json::to_writer(&mut *writer, &row).map_err(io::Error::other)?;
        count += 1;
    }
    write!(writer, "],\"count\":{count}}}")?;
    Ok(())
}

fn format_timestamp_ms(ms: f64) -> String {
    if !ms.is_finite() {
        return String::new();
    }
    DateTime::<Utc>::from_timestamp_millis(ms.round() as i64)
        .map(|dt| dt.to_rfc3339_opts(SecondsFormat::Millis, true))
        .unwrap_or_default()
}

fn cost_source_str(source: Option<&CostSource>) -> &'static str {
    match source {
        Some(CostSource::Recorded) => "recorded",
        Some(CostSource::Estimated) => "estimated",
        None => "",
    }
}

/// Neutralizes spreadsheet formula injection for text cells (leading `=`, `+`, `-`, `@`)
/// and applies RFC 4180 quoting.
pub(crate) fn format_csv_text_cell(value: &str) -> String {
    let neutralized = if value.starts_with(['=', '+', '-', '@']) {
        let mut s = String::with_capacity(value.len() + 1);
        s.push('\'');
        s.push_str(value);
        s
    } else {
        value.to_owned()
    };
    quote_rfc4180(&neutralized)
}

fn quote_rfc4180(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        let mut quoted = String::with_capacity(value.len() + 2);
        quoted.push('"');
        for ch in value.chars() {
            if ch == '"' {
                quoted.push('"');
            }
            quoted.push(ch);
        }
        quoted.push('"');
        quoted
    } else {
        value.to_owned()
    }
}

enum CsvCell<'a> {
    Text(&'a str),
    Uint(usize),
    Float(f64),
    OptFloat(Option<f64>),
    Empty,
}

fn write_csv_row<W: Write + ?Sized>(writer: &mut W, cells: &[CsvCell<'_>]) -> io::Result<()> {
    for (idx, cell) in cells.iter().enumerate() {
        if idx > 0 {
            writer.write_all(b",")?;
        }
        match cell {
            CsvCell::Text(text) => {
                let formatted = format_csv_text_cell(text);
                writer.write_all(formatted.as_bytes())?;
            }
            CsvCell::Uint(n) => {
                write!(writer, "{n}")?;
            }
            CsvCell::Float(n) | CsvCell::OptFloat(Some(n)) => {
                if n.is_finite() {
                    write!(writer, "{n}")?;
                }
            }
            CsvCell::OptFloat(None) | CsvCell::Empty => {}
        }
    }
    writer.write_all(b"\r\n")
}

fn write_sessions_csv_stream<W: Write + ?Sized>(
    writer: &mut W,
    heads: &mut dyn Iterator<Item = &SessionHead>,
    aliases: &HashMap<SessionReference, String>,
) -> io::Result<()> {
    write_csv_row(
        writer,
        &[
            CsvCell::Text("session_id"),
            CsvCell::Text("source_node_id"),
            CsvCell::Text("agent_name"),
            CsvCell::Text("display_title"),
            CsvCell::Text("title"),
            CsvCell::Text("project"),
            CsvCell::Text("project_kind"),
            CsvCell::Text("project_key"),
            CsvCell::Text("directory"),
            CsvCell::Text("time_created"),
            CsvCell::Text("time_updated"),
            CsvCell::Text("message_count"),
            CsvCell::Text("total_tokens"),
            CsvCell::Text("input_tokens"),
            CsvCell::Text("output_tokens"),
            CsvCell::Text("cache_read_tokens"),
            CsvCell::Text("cache_create_tokens"),
            CsvCell::Text("total_cost"),
            CsvCell::Text("cost_source"),
            CsvCell::Text("smart_tags"),
        ],
    )?;
    for head in heads {
        let alias = aliases.get(&head.reference).map(String::as_str);
        let row = SessionExportRowRef::from_head(head, alias);
        let tags = row.smart_tags.join(",");
        write_csv_row(
            writer,
            &[
                CsvCell::Text(row.session_id),
                CsvCell::Text(row.source_node_id),
                CsvCell::Text(row.agent_name),
                CsvCell::Text(row.display_title),
                CsvCell::Text(row.title),
                CsvCell::Text(row.project),
                CsvCell::Text(row.project_kind),
                CsvCell::Text(row.project_key),
                CsvCell::Text(row.directory),
                CsvCell::Text(&row.time_created),
                CsvCell::Text(&row.time_updated),
                CsvCell::Uint(row.message_count),
                CsvCell::Float(row.total_tokens),
                CsvCell::Float(row.input_tokens),
                CsvCell::Float(row.output_tokens),
                CsvCell::OptFloat(row.cache_read_tokens),
                CsvCell::OptFloat(row.cache_create_tokens),
                CsvCell::OptFloat(row.total_cost),
                CsvCell::Text(cost_source_str(row.cost_source)),
                CsvCell::Text(&tags),
            ],
        )?;
    }
    Ok(())
}

fn write_dashboard_csv<W: Write>(writer: &mut W, data: &DashboardData) -> io::Result<()> {
    write_csv_row(
        writer,
        &[
            CsvCell::Text("section"),
            CsvCell::Text("key"),
            CsvCell::Text("label"),
            CsvCell::Text("date"),
            CsvCell::Text("sessions"),
            CsvCell::Text("messages"),
            CsvCell::Text("tokens"),
            CsvCell::Text("input_tokens"),
            CsvCell::Text("output_tokens"),
            CsvCell::Text("cache_read_tokens"),
            CsvCell::Text("cache_create_tokens"),
            CsvCell::Text("cost"),
            CsvCell::Text("cost_recorded"),
            CsvCell::Text("cost_estimated"),
            CsvCell::Text("cost_source"),
        ],
    )?;

    // 1. Summary totals
    let totals = &data.aggregate.totals;
    write_csv_row(
        writer,
        &[
            CsvCell::Text("summary"),
            CsvCell::Text("totals"),
            CsvCell::Text("Totals"),
            CsvCell::Empty,
            CsvCell::Uint(totals.sessions),
            CsvCell::Uint(totals.messages),
            CsvCell::Float(totals.tokens),
            CsvCell::Empty,
            CsvCell::Empty,
            CsvCell::Float(totals.cache_read_tokens),
            CsvCell::Empty,
            CsvCell::Float(totals.cost),
            CsvCell::Float(totals.cost_recorded),
            CsvCell::Float(totals.cost_estimated),
            CsvCell::Text(cost_source_str(totals.cost_source.as_ref())),
        ],
    )?;

    // 2. Daily token & cost activity
    for day in &data.aggregate.daily_activity {
        let total_tokens = day.input + day.output + day.cache_read + day.cache_create;
        write_csv_row(
            writer,
            &[
                CsvCell::Text("daily_activity"),
                CsvCell::Text(&day.date),
                CsvCell::Text(&day.date),
                CsvCell::Text(&day.date),
                CsvCell::Uint(day.sessions),
                CsvCell::Uint(day.messages),
                CsvCell::Float(total_tokens),
                CsvCell::Float(day.input),
                CsvCell::Float(day.output),
                CsvCell::Float(day.cache_read),
                CsvCell::Float(day.cache_create),
                CsvCell::Float(day.cost),
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
            ],
        )?;
    }

    // 3. Model cost & token breakdown (full outer join: all priced models + all unpriced models)
    let dist_by_model: HashMap<&str, (usize, f64)> = data
        .aggregate
        .model_distribution
        .iter()
        .map(|entry| (entry.model.as_str(), (entry.sessions, entry.tokens)))
        .collect();
    let mut emitted_models: HashSet<&str> = HashSet::new();
    if let Some(model_costs) = &data.aggregate.model_cost {
        for entry in model_costs {
            emitted_models.insert(entry.model.as_str());
            let dist = dist_by_model.get(entry.model.as_str()).copied();
            write_csv_row(
                writer,
                &[
                    CsvCell::Text("model_cost"),
                    CsvCell::Text(&entry.model),
                    CsvCell::Text(&entry.model),
                    CsvCell::Empty,
                    match dist {
                        Some((sessions, _)) => CsvCell::Uint(sessions),
                        None => CsvCell::Empty,
                    },
                    CsvCell::Empty,
                    CsvCell::OptFloat(dist.map(|(_, tokens)| tokens)),
                    CsvCell::Empty,
                    CsvCell::Empty,
                    CsvCell::Empty,
                    CsvCell::Empty,
                    CsvCell::Float(entry.cost),
                    CsvCell::Float(entry.cost_recorded),
                    CsvCell::Float(entry.cost_estimated),
                    CsvCell::Empty,
                ],
            )?;
        }
    }
    for entry in &data.aggregate.model_distribution {
        if emitted_models.contains(entry.model.as_str()) {
            continue;
        }
        write_csv_row(
            writer,
            &[
                CsvCell::Text("model_cost"),
                CsvCell::Text(&entry.model),
                CsvCell::Text(&entry.model),
                CsvCell::Empty,
                CsvCell::Uint(entry.sessions),
                CsvCell::Empty,
                CsvCell::Float(entry.tokens),
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
            ],
        )?;
    }

    // 4. Per-agent breakdown
    for agent in &data.aggregate.per_agent {
        write_csv_row(
            writer,
            &[
                CsvCell::Text("per_agent"),
                CsvCell::Text(&agent.name),
                CsvCell::Text(&agent.display_name),
                CsvCell::Empty,
                CsvCell::Uint(agent.sessions),
                CsvCell::Uint(agent.messages),
                CsvCell::Float(agent.tokens),
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Float(agent.cost),
                CsvCell::Empty,
                CsvCell::Empty,
                CsvCell::Empty,
            ],
        )?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use codesesh_core::model::{ProjectIdentity, SessionStats};

    #[test]
    fn rfc4180_quoting_handles_commas_quotes_and_newlines() {
        assert_eq!(format_csv_text_cell("plain"), "plain");
        assert_eq!(format_csv_text_cell("hello, world"), "\"hello, world\"");
        assert_eq!(format_csv_text_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(format_csv_text_cell("line1\nline2"), "\"line1\nline2\"");
        assert_eq!(format_csv_text_cell("line1\r\nline2"), "\"line1\r\nline2\"");
    }

    #[test]
    fn formula_injection_prefixes_leading_trigger_characters() {
        assert_eq!(format_csv_text_cell("=SUM(A1:A2)"), "'=SUM(A1:A2)");
        assert_eq!(format_csv_text_cell("+1+1"), "'+1+1");
        assert_eq!(format_csv_text_cell("-2+3"), "'-2+3");
        assert_eq!(format_csv_text_cell("@HYPERLINK()"), "'@HYPERLINK()");
        assert_eq!(
            format_csv_text_cell("=CMD(\"calc\"),evil"),
            "\"'=CMD(\"\"calc\"\"),evil\""
        );
        assert_eq!(format_csv_text_cell("safe=value"), "safe=value");
    }

    #[test]
    fn write_csv_row_keeps_numeric_cells_unquoted() {
        let mut out = Vec::new();
        write_csv_row(
            &mut out,
            &[
                CsvCell::Text("=1+1"),
                CsvCell::Uint(42),
                CsvCell::Float(1.25),
                CsvCell::OptFloat(None),
                CsvCell::Empty,
            ],
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "'=1+1,42,1.25,,\r\n");
    }

    #[test]
    fn session_row_preserves_unknown_cost_missing_cache_and_non_double_counted_tokens() {
        let head = SessionHead {
            version: None,
            summary_files: None,
            reference: SessionReference {
                source_node_id: "local".into(),
                agent_name: "codex".into(),
                session_id: "s1".into(),
            },
            title: "Test".into(),
            directory: "/tmp".into(),
            display_title: None,
            parent_reference: None,
            project_identity: ProjectIdentity {
                kind: "path".into(),
                key: "/tmp".into(),
                display_name: "tmp".into(),
            },
            recorded_git_remotes: Vec::new(),
            project_identity_resolver_revision: None,
            project_identity_input_signature: None,
            time_created: 1_700_000_000_000.0,
            time_updated: 1_700_000_001_000.0,
            stats: SessionStats {
                cost_inputs: Vec::new(),
                message_count: 2,
                total_input_tokens: 1000.0,
                total_output_tokens: 200.0,
                total_cost: 0.0,
                cost_source: None,
                total_tokens: None,
                total_cache_read_tokens: None,
                total_cache_create_tokens: None,
            },
            model_usage: None,
            smart_tags: Vec::new(),
            smart_tags_source_updated_at: None,
            smart_tags_classifier_revision: None,
        };

        let row = SessionExportRowRef::from_head(&head, None);
        assert_eq!(row.total_tokens, 1200.0);
        assert_eq!(row.cache_read_tokens, None);
        assert_eq!(row.cache_create_tokens, None);
        assert_eq!(row.total_cost, None);

        // Even when cache tokens are present, fallback total_tokens must not double-count them.
        let mut with_cache = head;
        with_cache.stats.total_cache_read_tokens = Some(800.0);
        with_cache.stats.total_cache_create_tokens = Some(100.0);
        with_cache.stats.cost_source = Some(CostSource::Recorded);
        let row = SessionExportRowRef::from_head(&with_cache, None);
        assert_eq!(row.total_tokens, 1200.0);
        assert_eq!(row.cache_read_tokens, Some(800.0));
        assert_eq!(row.cache_create_tokens, Some(100.0));
        assert_eq!(row.total_cost, Some(0.0));
    }
}
