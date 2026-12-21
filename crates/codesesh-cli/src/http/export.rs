use super::{State, catalog, decorate, error, params::Params, search, sessions, streaming};
use axum::{
    extract::{RawQuery, State as AxumState},
    http::StatusCode,
    response::Response,
};
use chrono::{DateTime, SecondsFormat, Utc};
use codesesh_core::{
    model::{CostSource, SessionHead},
    session_list::SessionFilter,
    wire::DashboardData,
};
use serde::Serialize;
use std::{
    collections::HashMap,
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
struct SessionExportRow {
    session_id: String,
    source_node_id: String,
    agent_name: String,
    display_title: String,
    title: String,
    project: String,
    project_kind: String,
    project_key: String,
    directory: String,
    time_created: String,
    time_updated: String,
    message_count: usize,
    total_tokens: f64,
    input_tokens: f64,
    output_tokens: f64,
    cache_read_tokens: f64,
    cache_create_tokens: f64,
    total_cost: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_source: Option<CostSource>,
    smart_tags: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionsExportPayload {
    dataset: &'static str,
    exported_at: String,
    count: usize,
    sessions: Vec<SessionExportRow>,
}

impl From<SessionHead> for SessionExportRow {
    fn from(head: SessionHead) -> Self {
        let display_title = head
            .display_title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| head.title.clone());
        let cache_read_tokens = head.stats.total_cache_read_tokens.unwrap_or(0.0);
        let cache_create_tokens = head.stats.total_cache_create_tokens.unwrap_or(0.0);
        let total_tokens = head.stats.total_tokens.unwrap_or(
            head.stats.total_input_tokens
                + head.stats.total_output_tokens
                + cache_read_tokens
                + cache_create_tokens,
        );
        Self {
            session_id: head.reference.session_id,
            source_node_id: head.reference.source_node_id,
            agent_name: head.reference.agent_name,
            display_title,
            title: head.title,
            project: head.project_identity.display_name,
            project_kind: head.project_identity.kind,
            project_key: head.project_identity.key,
            directory: head.directory,
            time_created: format_timestamp_ms(head.time_created),
            time_updated: format_timestamp_ms(head.time_updated),
            message_count: head.stats.message_count,
            total_tokens,
            input_tokens: head.stats.total_input_tokens,
            output_tokens: head.stats.total_output_tokens,
            cache_read_tokens,
            cache_create_tokens,
            total_cost: head.stats.total_cost,
            cost_source: head.stats.cost_source,
            smart_tags: head.smart_tags,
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
            let rows = match load_sessions_for_export(&state, &params).await {
                Ok(rows) => rows,
                Err(response) => return response,
            };
            stream_session_rows(dataset, format, &filename, now, rows)
        }
        ExportDataset::Search => {
            let heads = match search::execute_search_for_export(&state, &params).await {
                Ok(heads) => heads,
                Err(response) => return response,
            };
            let rows: Vec<SessionExportRow> = heads.into_iter().map(Into::into).collect();
            stream_session_rows(dataset, format, &filename, now, rows)
        }
    }
}

fn stream_session_rows(
    dataset: ExportDataset,
    format: ExportFormat,
    filename: &str,
    now: DateTime<Utc>,
    rows: Vec<SessionExportRow>,
) -> Response {
    let exported_at = now.to_rfc3339_opts(SecondsFormat::Millis, true);
    streaming::stream_attachment(
        format.content_type(),
        filename,
        move |writer| match format {
            ExportFormat::Csv => write_sessions_csv(writer, &rows),
            ExportFormat::Json => {
                let payload = SessionsExportPayload {
                    dataset: dataset.as_str(),
                    exported_at,
                    count: rows.len(),
                    sessions: rows,
                };
                serde_json::to_writer(writer, &payload).map_err(io::Error::other)
            }
        },
    )
}

async fn load_sessions_for_export(
    state: &State,
    params: &Params,
) -> Result<Vec<SessionExportRow>, Response> {
    let project = params
        .project()
        .map_err(|e| error(StatusCode::BAD_REQUEST, &e))?;
    let (from, to) = params
        .window(&state.options)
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
    let mut rows = Vec::with_capacity(items.len());
    for item in items {
        if let Some(ref name) = project_name {
            let matches_name = item
                .project_identity
                .display_name
                .to_lowercase()
                .contains(name)
                || item.directory.to_lowercase().contains(name);
            if !matches_name {
                continue;
            }
        }
        if cost_min.is_some_and(|min| item.stats.total_cost < min) {
            continue;
        }
        if cost_max.is_some_and(|max| item.stats.total_cost > max) {
            continue;
        }
        let mut head = (*item).clone();
        decorate(&mut head, &aliases);
        rows.push(head.into());
    }
    Ok(rows)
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
    Empty,
}

fn write_csv_row<W: Write>(writer: &mut W, cells: &[CsvCell<'_>]) -> io::Result<()> {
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
            CsvCell::Float(n) => {
                if n.is_finite() {
                    write!(writer, "{n}")?;
                }
            }
            CsvCell::Empty => {}
        }
    }
    writer.write_all(b"\r\n")
}

fn write_sessions_csv<W: Write>(writer: &mut W, rows: &[SessionExportRow]) -> io::Result<()> {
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
    for row in rows {
        let tags = row.smart_tags.join(",");
        write_csv_row(
            writer,
            &[
                CsvCell::Text(&row.session_id),
                CsvCell::Text(&row.source_node_id),
                CsvCell::Text(&row.agent_name),
                CsvCell::Text(&row.display_title),
                CsvCell::Text(&row.title),
                CsvCell::Text(&row.project),
                CsvCell::Text(&row.project_kind),
                CsvCell::Text(&row.project_key),
                CsvCell::Text(&row.directory),
                CsvCell::Text(&row.time_created),
                CsvCell::Text(&row.time_updated),
                CsvCell::Uint(row.message_count),
                CsvCell::Float(row.total_tokens),
                CsvCell::Float(row.input_tokens),
                CsvCell::Float(row.output_tokens),
                CsvCell::Float(row.cache_read_tokens),
                CsvCell::Float(row.cache_create_tokens),
                CsvCell::Float(row.total_cost),
                CsvCell::Text(cost_source_str(row.cost_source.as_ref())),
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

    // 3. Model cost & token breakdown
    let dist_by_model: HashMap<&str, (usize, f64)> = data
        .aggregate
        .model_distribution
        .iter()
        .map(|entry| (entry.model.as_str(), (entry.sessions, entry.tokens)))
        .collect();
    if let Some(model_costs) = &data.aggregate.model_cost {
        for entry in model_costs {
            let (sessions, tokens) = dist_by_model
                .get(entry.model.as_str())
                .copied()
                .unwrap_or((0, 0.0));
            write_csv_row(
                writer,
                &[
                    CsvCell::Text("model_cost"),
                    CsvCell::Text(&entry.model),
                    CsvCell::Text(&entry.model),
                    CsvCell::Empty,
                    CsvCell::Uint(sessions),
                    CsvCell::Empty,
                    CsvCell::Float(tokens),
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
    } else {
        for entry in &data.aggregate.model_distribution {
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
                CsvCell::Empty,
            ],
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "'=1+1,42,1.25,\r\n");
    }
}
