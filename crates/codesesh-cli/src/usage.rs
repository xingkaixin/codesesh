use crate::{options, query};
use anyhow::{Context, Result, bail};
use chrono::{NaiveDate, NaiveDateTime, Utc};
use codesesh_core::{
    analytics::{
        DashboardTimeZone, UsageMode, UsageModelBreakdown, UsageOptions, UsageReport,
        build_usage_report,
    },
    discovery::PathEnvironment,
};
use std::fmt::Write;

pub async fn run_usage_cli(
    args: &options::Args,
    environment: &PathEnvironment,
    mode: options::UsageModeArg,
    breakdown: bool,
    timezone: Option<&str>,
    limit: Option<usize>,
) -> Result<()> {
    let tz_name = timezone
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into()));
    let time_zone: DashboardTimeZone = tz_name
        .parse()
        .map_err(|err: &str| anyhow::anyhow!("{err}: {tz_name}"))?;

    let days = query::parse_cli_days(args.days.as_deref())?;
    let (from, to) = resolve_usage_window(
        days,
        args.from.as_deref(),
        args.to.as_deref(),
        &time_zone,
        timezone.is_some(),
        Utc::now().timestamp_millis() as f64,
    )?;
    let cwd = query::resolve_cwd(args.cwd.as_deref())?;
    let (single_agent, scoped_agents) = query::parse_agent_filter(args.agent.as_deref());
    let agents: Vec<String> = if !scoped_agents.is_empty() {
        scoped_agents
    } else {
        single_agent.into_iter().collect()
    };

    let usage_mode = match mode {
        options::UsageModeArg::Daily => UsageMode::Daily,
        options::UsageModeArg::Weekly => UsageMode::Weekly,
        options::UsageModeArg::Monthly => UsageMode::Monthly,
        options::UsageModeArg::Session => UsageMode::Session,
    };
    let no_cache = !args.cache || args.no_cache;
    let env = environment.clone();
    let tz_for_task = time_zone.clone();

    let report = tokio::task::spawn_blocking(move || -> Result<UsageReport> {
        let cache = query::open_query_cache(&env, &agents, no_cache)?;
        let heads = cache.cache().snapshot()?;
        build_usage_report(
            cache.cache().connection(),
            &heads,
            &UsageOptions {
                mode: usage_mode,
                agents: &agents,
                cwd: cwd.as_deref(),
                from,
                to,
                time_zone: &tz_for_task,
                breakdown,
                limit,
            },
        )
    })
    .await??;

    if args.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        print!("{}", render_usage_table(&report, &time_zone));
    }
    Ok(())
}

fn parse_date_in_zone(
    value: Option<&str>,
    end: bool,
    zone: &DashboardTimeZone,
) -> Result<Option<f64>> {
    let Some(value) = value.filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if value.len() == 10 && value.as_bytes()[4] == b'-' && value.as_bytes()[7] == b'-' {
        let mut date = NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .with_context(|| format!("Invalid date: {value}"))?;
        if end {
            date = date.succ_opt().context("Invalid date")?;
        }
        let timestamp = zone
            .local_datetime_ms(date.and_hms_opt(0, 0, 0).context("Invalid date")?)
            .context("Invalid local date")?;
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
        if let Ok(dt) = NaiveDateTime::parse_from_str(value, format) {
            return Ok(Some(
                zone.local_datetime_ms(dt).context("Invalid local date")?,
            ));
        }
    }
    bail!("Invalid date: {value}")
}

fn resolve_usage_window(
    days: Option<u32>,
    from_raw: Option<&str>,
    to_raw: Option<&str>,
    zone: &DashboardTimeZone,
    explicit_timezone: bool,
    now_ms: f64,
) -> Result<(Option<f64>, f64)> {
    let (from, to_opt) = if explicit_timezone {
        let from = parse_date_in_zone(from_raw, false, zone)?;
        let to = parse_date_in_zone(to_raw, true, zone)?;
        if from.zip(to).is_some_and(|(start, end)| start > end) {
            bail!("Invalid time window: from must not be after to");
        }
        let effective_to = to.unwrap_or(now_ms);
        let from = from.or_else(|| {
            let days = days.filter(|v| *v > 0)?;
            zone.add_days(zone.start_of_day(effective_to), -(i64::from(days) - 1))
        });
        (from, to)
    } else {
        query::resolve_time_window(days, from_raw, to_raw)?
    };
    Ok((from, to_opt.unwrap_or(now_ms)))
}

fn format_int(value: f64) -> String {
    let rounded = if value.is_finite() && value > 0.0 {
        value.round() as u64
    } else {
        0
    };
    format_u64(rounded)
}

fn format_u64(value: u64) -> String {
    let digits = value.to_string();
    let len = digits.len();
    if len <= 3 {
        return digits;
    }
    let mut out = String::with_capacity(len + (len - 1) / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_recorded_cell(amount: f64) -> String {
    if amount > 0.0 {
        format!("${amount:.4}")
    } else {
        "-".into()
    }
}

fn format_estimated_cell(amount: f64) -> String {
    if amount > 0.0 {
        format!("~${amount:.4}")
    } else {
        "-".into()
    }
}

fn format_total_cost_cell(total: f64, estimated: f64) -> String {
    if total <= 0.0 {
        "$0.0000".into()
    } else if estimated > 0.0 {
        format!("~${total:.4}")
    } else {
        format!("${total:.4}")
    }
}

fn push_model_rows(rows: &mut Vec<Vec<String>>, models: &[UsageModelBreakdown]) {
    for model in models {
        let cache = model.cache_read_tokens + model.cache_create_tokens;
        rows.push(vec![
            format!("  - {}", model.model),
            String::new(),
            format_int(model.input_tokens),
            format_int(model.output_tokens),
            format_int(cache),
            format_recorded_cell(model.cost_recorded),
            format_estimated_cell(model.cost_estimated),
            format_total_cost_cell(model.total_cost, model.cost_estimated),
        ]);
    }
}

pub fn render_usage_table(report: &UsageReport, zone: &DashboardTimeZone) -> String {
    let (headers, left_cols): (Vec<String>, usize) = match report.mode {
        UsageMode::Daily => (
            vec![
                "Date".into(),
                "Sessions".into(),
                "Input".into(),
                "Output".into(),
                "Cache".into(),
                "Recorded".into(),
                "Estimated".into(),
                "Total".into(),
            ],
            1,
        ),
        UsageMode::Weekly => (
            vec![
                "Week".into(),
                "Sessions".into(),
                "Input".into(),
                "Output".into(),
                "Cache".into(),
                "Recorded".into(),
                "Estimated".into(),
                "Total".into(),
            ],
            1,
        ),
        UsageMode::Monthly => (
            vec![
                "Month".into(),
                "Sessions".into(),
                "Input".into(),
                "Output".into(),
                "Cache".into(),
                "Recorded".into(),
                "Estimated".into(),
                "Total".into(),
            ],
            1,
        ),
        UsageMode::Session => (
            vec![
                "Session".into(),
                "Updated".into(),
                "Input".into(),
                "Output".into(),
                "Cache".into(),
                "Recorded".into(),
                "Estimated".into(),
                "Total".into(),
            ],
            2,
        ),
    };

    let mut body_rows: Vec<Vec<String>> = Vec::new();
    if let Some(buckets) = &report.buckets {
        for bucket in buckets {
            let cache = bucket.cache_read_tokens + bucket.cache_create_tokens;
            body_rows.push(vec![
                bucket.period.clone(),
                format_u64(bucket.sessions as u64),
                format_int(bucket.input_tokens),
                format_int(bucket.output_tokens),
                format_int(cache),
                format_recorded_cell(bucket.cost_recorded),
                format_estimated_cell(bucket.cost_estimated),
                format_total_cost_cell(bucket.total_cost, bucket.cost_estimated),
            ]);
            if let Some(models) = &bucket.models {
                push_model_rows(&mut body_rows, models);
            }
        }
    } else if let Some(sessions) = &report.sessions {
        for session in sessions {
            let cache = session.cache_read_tokens + session.cache_create_tokens;
            let updated = zone
                .format_local_datetime(session.time_updated)
                .unwrap_or_else(|| "-".into());
            body_rows.push(vec![
                session.ref_str.clone(),
                updated,
                format_int(session.input_tokens),
                format_int(session.output_tokens),
                format_int(cache),
                format_recorded_cell(session.cost_recorded),
                format_estimated_cell(session.cost_estimated),
                format_total_cost_cell(session.total_cost, session.cost_estimated),
            ]);
            if let Some(models) = &session.models {
                push_model_rows(&mut body_rows, models);
            }
        }
    }

    let total_cache = report.totals.cache_read_tokens + report.totals.cache_create_tokens;
    let total_second_col = match report.mode {
        UsageMode::Session => format!("{} sessions", format_u64(report.totals.sessions as u64)),
        _ => format_u64(report.totals.sessions as u64),
    };
    let footer_row = vec![
        "Total".into(),
        total_second_col,
        format_int(report.totals.input_tokens),
        format_int(report.totals.output_tokens),
        format_int(total_cache),
        format_recorded_cell(report.totals.cost_recorded),
        format_estimated_cell(report.totals.cost_estimated),
        format_total_cost_cell(report.totals.total_cost, report.totals.cost_estimated),
    ];

    let col_count = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in body_rows.iter().chain(std::iter::once(&footer_row)) {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }

    let mut out = String::new();
    write_row(&mut out, &headers, &widths, left_cols);
    write_separator(&mut out, &widths);
    for row in &body_rows {
        write_row(&mut out, row, &widths, left_cols);
    }
    if !body_rows.is_empty() {
        write_separator(&mut out, &widths);
    }
    write_row(&mut out, &footer_row, &widths, left_cols);
    if report.totals.cost_estimated > 0.0 {
        let _ = writeln!(out, "Note: ~ indicates estimated cost.");
    }
    let _ = col_count;
    out
}

fn write_row(out: &mut String, row: &[String], widths: &[usize], left_cols: usize) {
    let mut line = String::new();
    for (i, cell) in row.iter().enumerate() {
        if i > 0 {
            line.push_str("  ");
        }
        let width = widths[i];
        let char_len = cell.chars().count();
        let pad = width.saturating_sub(char_len);
        if i < left_cols {
            line.push_str(cell);
            for _ in 0..pad {
                line.push(' ');
            }
        } else {
            for _ in 0..pad {
                line.push(' ');
            }
            line.push_str(cell);
        }
    }
    let _ = writeln!(out, "{}", line.trim_end());
}

fn write_separator(out: &mut String, widths: &[usize]) {
    let mut line = String::new();
    for (i, &width) in widths.iter().enumerate() {
        if i > 0 {
            line.push_str("  ");
        }
        for _ in 0..width {
            line.push('-');
        }
    }
    let _ = writeln!(out, "{line}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use codesesh_core::{
        analytics::{UsageBucket, UsageModelBreakdown, UsageSessionEntry, UsageTotals},
        model::{CostSource, SessionReference},
    };

    #[test]
    fn renders_daily_table_with_breakdown_and_estimated_marker() {
        let zone: DashboardTimeZone = "UTC".parse().unwrap();
        let report = UsageReport {
            mode: UsageMode::Daily,
            time_zone: "UTC".into(),
            from: None,
            to: 1_772_409_600_000.0,
            totals: UsageTotals {
                sessions: 2,
                messages: 4,
                input_tokens: 1500.0,
                output_tokens: 300.0,
                cache_read_tokens: 400.0,
                cache_create_tokens: 50.0,
                total_tokens: 2250.0,
                cost_recorded: 0.25,
                cost_estimated: 0.10,
                total_cost: 0.35,
                cost_source: Some(CostSource::Estimated),
            },
            buckets: Some(vec![UsageBucket {
                period: "2026-03-01".into(),
                sessions: 2,
                messages: 4,
                input_tokens: 1500.0,
                output_tokens: 300.0,
                cache_read_tokens: 400.0,
                cache_create_tokens: 50.0,
                total_tokens: 2250.0,
                cost_recorded: 0.25,
                cost_estimated: 0.10,
                total_cost: 0.35,
                cost_source: Some(CostSource::Estimated),
                models: Some(vec![
                    UsageModelBreakdown {
                        model: "claude-sonnet-4".into(),
                        input_tokens: 1000.0,
                        output_tokens: 200.0,
                        cache_read_tokens: 400.0,
                        cache_create_tokens: 50.0,
                        total_tokens: 1650.0,
                        cost_recorded: 0.25,
                        cost_estimated: 0.0,
                        total_cost: 0.25,
                        cost_source: Some(CostSource::Recorded),
                    },
                    UsageModelBreakdown {
                        model: "gpt-5".into(),
                        input_tokens: 500.0,
                        output_tokens: 100.0,
                        cache_read_tokens: 0.0,
                        cache_create_tokens: 0.0,
                        total_tokens: 600.0,
                        cost_recorded: 0.0,
                        cost_estimated: 0.10,
                        total_cost: 0.10,
                        cost_source: Some(CostSource::Estimated),
                    },
                ]),
            }]),
            sessions: None,
        };
        let rendered = render_usage_table(&report, &zone);
        assert!(rendered.contains("Date"));
        assert!(rendered.contains("2026-03-01"));
        assert!(rendered.contains("  - claude-sonnet-4"));
        assert!(rendered.contains("  - gpt-5"));
        assert!(rendered.contains("$0.2500"));
        assert!(rendered.contains("~$0.1000"));
        assert!(rendered.contains("~$0.3500"));
        assert!(rendered.contains("Total"));
        assert!(rendered.contains("Note: ~ indicates estimated cost."));
    }

    #[test]
    fn renders_empty_and_session_tables() {
        let zone: DashboardTimeZone = "UTC".parse().unwrap();
        let empty = UsageReport {
            mode: UsageMode::Monthly,
            time_zone: "UTC".into(),
            from: None,
            to: 1_772_409_600_000.0,
            totals: UsageTotals::default(),
            buckets: Some(Vec::new()),
            sessions: None,
        };
        let rendered_empty = render_usage_table(&empty, &zone);
        assert!(rendered_empty.contains("Month"));
        assert!(rendered_empty.contains("Total"));
        assert!(rendered_empty.contains("$0.0000"));
        assert!(!rendered_empty.contains("Note: ~ indicates estimated cost."));

        let session = UsageReport {
            mode: UsageMode::Session,
            time_zone: "UTC".into(),
            from: None,
            to: 1_772_409_600_000.0,
            totals: UsageTotals {
                sessions: 1,
                messages: 2,
                input_tokens: 100.0,
                output_tokens: 50.0,
                cache_read_tokens: 0.0,
                cache_create_tokens: 0.0,
                total_tokens: 150.0,
                cost_recorded: 0.05,
                cost_estimated: 0.0,
                total_cost: 0.05,
                cost_source: Some(CostSource::Recorded),
            },
            buckets: None,
            sessions: Some(vec![UsageSessionEntry {
                reference: SessionReference {
                    source_node_id: "local".into(),
                    agent_name: "codex".into(),
                    session_id: "s1".into(),
                },
                ref_str: "codex://s1".into(),
                agent: "codex".into(),
                title: "Fix bug".into(),
                project: "codesesh".into(),
                time_updated: 1_772_323_200_000.0,
                messages: 2,
                input_tokens: 100.0,
                output_tokens: 50.0,
                cache_read_tokens: 0.0,
                cache_create_tokens: 0.0,
                total_tokens: 150.0,
                cost_recorded: 0.05,
                cost_estimated: 0.0,
                total_cost: 0.05,
                cost_source: Some(CostSource::Recorded),
                models: None,
            }]),
        };
        let rendered_session = render_usage_table(&session, &zone);
        assert!(rendered_session.contains("Session"));
        assert!(rendered_session.contains("codex://s1"));
        assert!(rendered_session.contains("1 sessions"));
        assert!(rendered_session.contains("$0.0500"));
    }

    #[test]
    fn resolves_usage_window_in_explicit_timezone() {
        let utc: DashboardTimeZone = "UTC".parse().unwrap();
        let tokyo: DashboardTimeZone = "Asia/Tokyo".parse().unwrap();
        let now = chrono::DateTime::parse_from_rfc3339("2026-03-10T12:00:00Z")
            .unwrap()
            .timestamp_millis() as f64;
        let (utc_from, utc_to) = resolve_usage_window(
            None,
            Some("2026-03-01"),
            Some("2026-03-01"),
            &utc,
            true,
            now,
        )
        .unwrap();
        let (tokyo_from, tokyo_to) = resolve_usage_window(
            None,
            Some("2026-03-01"),
            Some("2026-03-01"),
            &tokyo,
            true,
            now,
        )
        .unwrap();
        // Tokyo is UTC+9, so 2026-03-01 00:00 JST is 9 hours earlier than 2026-03-01 00:00 UTC.
        assert_eq!(utc_from.unwrap() - tokyo_from.unwrap(), 9.0 * 3_600_000.0);
        assert_eq!(utc_to - tokyo_to, 9.0 * 3_600_000.0);

        assert!(
            resolve_usage_window(
                None,
                Some("2026-03-05"),
                Some("2026-03-01"),
                &utc,
                true,
                now
            )
            .is_err()
        );
    }
}
