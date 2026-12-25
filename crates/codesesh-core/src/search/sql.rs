use super::{ProjectScope, SearchOptions};
use crate::analytics::{self, DashboardScope};
use rusqlite::{Connection, types::Value};

#[derive(Default)]
pub struct Filters {
    pub clauses: Vec<String>,
    pub params: Vec<Value>,
    pub has_dynamic_sql: bool,
}
impl Filters {
    pub fn text(&mut self, clause: &str, value: &str) {
        self.clauses.push(clause.into());
        self.params.push(value.to_owned().into());
    }
    pub fn where_sql(&self) -> String {
        if self.clauses.is_empty() {
            String::new()
        } else {
            format!(" AND {}", self.clauses.join(" AND "))
        }
    }
}

pub fn like_pattern(value: &str) -> String {
    let mut result = String::from("%");
    for c in value.trim().to_lowercase().chars() {
        if matches!(c, '\\' | '%' | '_') {
            result.push('\\');
        }
        result.push(c);
    }
    result.push('%');
    result
}

pub fn normalize_file(value: &str) -> &str {
    {
        let value = value.trim();
        let value = value.strip_prefix('"').unwrap_or(value);
        value.strip_suffix('"').unwrap_or(value)
    }
}

pub fn file_filter(filters: &mut Filters, value: &str) {
    let path = normalize_file(value);
    if path.chars().count() >= 3 {
        filters.text(
            "fa.rowid IN (SELECT rowid FROM session_file_activity_path_fts WHERE path MATCH ?)",
            &format!("\"{}\"", path.replace('"', "\"\"")),
        );
    } else {
        filters.text("LOWER(fa.path) LIKE ? ESCAPE '\\'", &like_pattern(value));
    }
}

fn project_scope(filters: &mut Filters, scope: &ProjectScope) {
    filters.clauses.push("((s.project_identity_kind = ? AND s.project_identity_key = ?) OR (s.directory <> '' AND (codesesh_project_scope_path(s.directory) = ? OR instr(codesesh_project_scope_path(s.directory), rtrim(?, '/') || '/') = 1 OR instr(?, codesesh_project_scope_path(s.directory) || '/') = 1)))".into());
    filters.params.extend([
        scope.identity.kind.clone().into(),
        scope.identity.key.clone().into(),
        scope.path.clone().into(),
        scope.path.clone().into(),
        scope.path.clone().into(),
    ]);
}

#[derive(Default)]
pub struct FilterParts {
    pub impossible: bool,
    pub session_cheap: Filters,
    pub message_cheap: Filters,
    pub extra: Filters,
}

impl FilterParts {
    pub fn into_filters(mut self) -> Filters {
        self.session_cheap.clauses.extend(self.extra.clauses);
        self.session_cheap.params.extend(self.extra.params);
        self.session_cheap.has_dynamic_sql |= self.extra.has_dynamic_sql;
        self.session_cheap
    }
}

const DIRECT_MODEL_REF_BIND_LIMIT: usize = 200;
const DIRECT_TOOL_ROW_PROBE_LIMIT: usize = 500;

pub fn build_parts(
    connection: &Connection,
    options: &SearchOptions,
) -> rusqlite::Result<FilterParts> {
    let mut parts = FilterParts::default();
    if let (Some(from), Some(to)) = (options.from, options.to)
        && from > to
    {
        parts.impossible = true;
        parts.session_cheap.clauses.push("0".into());
    }
    if options.project_kind.is_some() != options.project_key.is_some() {
        parts.impossible = true;
        parts.session_cheap.clauses.push("0".into());
    }
    if parts.impossible {
        return Ok(parts);
    }
    if let Some(scope) = &options.query_scope {
        if let Some(source) = &scope.source_node_id {
            parts.session_cheap.text("s.source_node_id = ?", source);
            parts.message_cheap.text("m.source_node_id = ?", source);
        }
        if !scope.agents.is_empty() {
            let placeholders = vec!["?"; scope.agents.len()].join(",");
            parts
                .session_cheap
                .clauses
                .push(format!("s.agent_name IN ({placeholders})"));
            parts
                .session_cheap
                .params
                .extend(scope.agents.iter().map(|v| Value::Text(v.clone())));
            parts
                .message_cheap
                .clauses
                .push(format!("m.agent_name IN ({placeholders})"));
            parts
                .message_cheap
                .params
                .extend(scope.agents.iter().map(|v| Value::Text(v.clone())));
        }
        if let Some(project) = &scope.project_scope {
            project_scope(&mut parts.extra, project);
        }
    }
    if let Some(model) = &options.model {
        let query_scope_where = parts.session_cheap.where_sql() + &parts.extra.where_sql();
        let query_scope_params: Vec<Value> = parts
            .session_cheap
            .params
            .iter()
            .chain(&parts.extra.params)
            .cloned()
            .collect();
        let scope = DashboardScope {
            agent: options.agent.clone(),
            project_kind: options.project_kind.clone(),
            project_key: options.project_key.clone(),
        };
        let references = analytics::model_entry_refs(
            connection,
            &query_scope_where,
            &query_scope_params,
            &scope,
            model,
            options.from,
            options.to,
        )?;
        if references.is_empty() {
            parts.impossible = true;
            parts.session_cheap.clauses.push("0".into());
            return Ok(parts);
        } else if references.len() <= DIRECT_MODEL_REF_BIND_LIMIT {
            let mut placeholders = String::with_capacity(references.len() * 8);
            for (i, reference) in references.iter().enumerate() {
                if i > 0 {
                    placeholders.push(',');
                }
                placeholders.push_str("(?,?,?)");
                parts
                    .session_cheap
                    .params
                    .push(Value::Text(reference.source_node_id.clone()));
                parts
                    .session_cheap
                    .params
                    .push(Value::Text(reference.agent_name.clone()));
                parts
                    .session_cheap
                    .params
                    .push(Value::Text(reference.session_id.clone()));
            }
            parts.session_cheap.clauses.push(format!(
                "(s.source_node_id,s.agent_name,s.session_id) IN (VALUES {placeholders})"
            ));
            parts.session_cheap.has_dynamic_sql = true;
        } else {
            let encoded = analytics::encode_references(references.iter());
            parts
                .session_cheap
                .text(&analytics::reference_condition("s"), &encoded);
        }
    } else {
        for (clause, value) in [
            ("s.activity_time >= ?", options.from),
            ("s.activity_time <= ?", options.to),
        ] {
            if let Some(value) = value {
                parts.session_cheap.clauses.push(clause.into());
                parts.session_cheap.params.push(value.into());
            }
        }
    }
    if let Some(agent) = &options.agent {
        parts.session_cheap.text("s.agent_name = ?", agent);
        parts.message_cheap.text("m.agent_name = ?", agent);
    }
    if let (Some(kind), Some(key)) = (&options.project_kind, &options.project_key) {
        parts
            .session_cheap
            .text("s.project_identity_kind = ?", kind);
        parts.session_cheap.text("s.project_identity_key = ?", key);
    }
    if let Some(scope) = &options.project_scope {
        project_scope(&mut parts.extra, scope);
    }
    if let Some(project) = &options.project {
        parts.extra.clauses.push("(LOWER(s.project_identity_key) LIKE ? ESCAPE '\\' OR LOWER(s.project_display_name) LIKE ? ESCAPE '\\' OR LOWER(s.directory) LIKE ? ESCAPE '\\')".into());
        parts
            .extra
            .params
            .extend(std::iter::repeat_n(Value::Text(like_pattern(project)), 3));
    }
    for tag in &options.tags {
        parts
            .extra
            .text("s.smart_tags_json LIKE ?", &format!("%\"{tag}\"%"));
    }
    let mut narrowed_tool_sessions: Option<std::collections::BTreeSet<(String, String, String)>> =
        None;
    let mut fallback_tools = Vec::new();
    for tool in &options.tools {
        let tool = tool.trim().to_lowercase();
        if tool.is_empty() {
            continue;
        }
        let mut probe = connection.prepare_cached(
            "SELECT source_node_id, agent_name, session_id FROM message_tools WHERE tool_name = ? LIMIT ?",
        )?;
        let rows = probe
            .query_map(
                rusqlite::params![&tool, (DIRECT_TOOL_ROW_PROBE_LIMIT + 1) as i64],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if rows.is_empty() {
            parts.impossible = true;
            parts.session_cheap.clauses.push("0".into());
            return Ok(parts);
        }
        if rows.len() <= DIRECT_TOOL_ROW_PROBE_LIMIT {
            let distinct: std::collections::BTreeSet<_> = rows.into_iter().collect();
            if distinct.len() <= DIRECT_MODEL_REF_BIND_LIMIT {
                match &mut narrowed_tool_sessions {
                    Some(existing) => existing.retain(|key| distinct.contains(key)),
                    None => narrowed_tool_sessions = Some(distinct),
                }
                if narrowed_tool_sessions
                    .as_ref()
                    .is_some_and(std::collections::BTreeSet::is_empty)
                {
                    parts.impossible = true;
                    parts.session_cheap.clauses.push("0".into());
                    return Ok(parts);
                }
                continue;
            }
        }
        fallback_tools.push(tool);
    }
    if let Some(references) = narrowed_tool_sessions {
        let mut placeholders = String::with_capacity(references.len() * 8);
        for (i, (source_node_id, agent_name, session_id)) in references.into_iter().enumerate() {
            if i > 0 {
                placeholders.push(',');
            }
            placeholders.push_str("(?,?,?)");
            parts.session_cheap.params.push(Value::Text(source_node_id));
            parts.session_cheap.params.push(Value::Text(agent_name));
            parts.session_cheap.params.push(Value::Text(session_id));
        }
        parts.session_cheap.clauses.push(format!(
            "(s.source_node_id,s.agent_name,s.session_id) IN (VALUES {placeholders})"
        ));
        parts.session_cheap.has_dynamic_sql = true;
    }
    for tool in fallback_tools {
        parts.extra.text("EXISTS (SELECT 1 FROM message_tools mt WHERE mt.tool_name = ? AND mt.source_node_id = s.source_node_id AND mt.agent_name = s.agent_name AND mt.session_id = s.session_id)", &tool);
    }
    if options.file.is_some() || options.file_kind.is_some() {
        let mut files = Filters::default();
        files.clauses.extend([
            "fa.source_node_id = s.source_node_id".into(),
            "fa.agent_name = s.agent_name".into(),
            "fa.session_id = s.session_id".into(),
        ]);
        if let Some(file) = &options.file {
            file_filter(&mut files, file);
        }
        if let Some(kind) = &options.file_kind {
            files.text("fa.kind = ?", kind);
        }
        parts.extra.clauses.push(format!(
            "EXISTS (SELECT 1 FROM session_file_activity fa WHERE {})",
            files.clauses.join(" AND ")
        ));
        parts.extra.params.extend(files.params);
    }
    let mut costs = Vec::new();
    if let Some(value) = options.cost_min {
        costs.push(if options.cost_min_exclusive {
            "SUM(own_cost) > ?"
        } else {
            "SUM(own_cost) >= ?"
        });
        parts.extra.params.push(value.into());
    }
    if let Some(value) = options.cost_max {
        costs.push(if options.cost_max_exclusive {
            "SUM(own_cost) < ?"
        } else {
            "SUM(own_cost) <= ?"
        });
        parts.extra.params.push(value.into());
    }
    if !costs.is_empty() {
        parts.extra.clauses.push(format!("EXISTS (WITH RECURSIVE session_subtree(source_node_id,agent_name,session_id,own_cost) AS (SELECT s.source_node_id,s.agent_name,s.session_id,s.total_cost UNION SELECT child.source_node_id,child.agent_name,child.session_id,child.total_cost FROM sessions child JOIN session_subtree parent ON child.source_node_id = parent.source_node_id AND child.parent_agent_name = parent.agent_name AND child.parent_session_id = parent.session_id WHERE child.publication_id IS NULL) SELECT SUM(own_cost) FROM session_subtree HAVING {})", costs.join(" AND ")));
    }
    Ok(parts)
}

pub fn build(connection: &Connection, options: &SearchOptions) -> rusqlite::Result<Filters> {
    Ok(build_parts(connection, options)?.into_filters())
}
