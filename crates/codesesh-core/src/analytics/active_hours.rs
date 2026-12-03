use super::{DashboardScope, DashboardTimeZone, time_zone::SlotCache};
use crate::{session_list::SessionTreeView, wire::DashboardActiveHours};
use rusqlite::Connection;

#[cfg(test)]
pub fn active_hours(
    connection: &Connection,
    sessions: &[crate::model::SessionHead],
    scope: &DashboardScope,
    from: Option<f64>,
    to: f64,
    time_zone: DashboardTimeZone,
) -> rusqlite::Result<DashboardActiveHours> {
    let tree = crate::session_list::SessionTree::new(sessions);
    active_hours_with_tree(connection, &tree.view(), scope, from, to, time_zone)
}

pub(crate) fn active_hours_with_tree(
    connection: &Connection,
    tree: &SessionTreeView<'_>,
    scope: &DashboardScope,
    from: Option<f64>,
    to: f64,
    time_zone: DashboardTimeZone,
) -> rusqlite::Result<DashboardActiveHours> {
    let mut counts = vec![0_usize; 84];
    let has_allowed = tree
        .sessions
        .iter()
        .any(|s| s.parent_reference.is_none() && scope.matches(s));
    if !has_allowed {
        return Ok(DashboardActiveHours {
            time_zone: time_zone.name().into(),
            counts,
        });
    }
    let unfiltered = scope.is_unfiltered();
    // Covering index scan avoids both json_each serialization and per-message joins to sessions.
    // Rows are ordered by time_created, so caching the verified local 2-hour slot bounds skips
    // almost all timezone conversions while staying exact for arbitrary fixed offsets and DST.
    let mut slot_cache = SlotCache::default();
    let mut last_idx: Option<usize> = None;
    let mut last_allowed = false;
    let mut query = connection.prepare_cached(
        "SELECT m.time_created, m.source_node_id, m.agent_name, m.session_id \
         FROM messages m INDEXED BY idx_messages_user_activity \
         WHERE m.role='user' AND m.automated=0 AND m.time_created>0 AND m.time_created BETWEEN ?2 AND ?1",
    )?;
    let mut rows = query.query(rusqlite::params![to, from.unwrap_or(0.0)])?;
    while let Some(row) = rows.next()? {
        let source_node_id = row.get_ref(1)?.as_str().unwrap_or("");
        let agent_name = row.get_ref(2)?.as_str().unwrap_or("");
        let session_id = row.get_ref(3)?.as_str().unwrap_or("");
        let allowed = if let Some(prev) = last_idx
            && {
                let r = &tree.sessions[prev].reference;
                r.session_id == session_id
                    && r.agent_name == agent_name
                    && r.source_node_id == source_node_id
            } {
            last_allowed
        } else if let Some(idx) = tree.lookup_ref(source_node_id, agent_name, session_id) {
            let s = tree.sessions[idx];
            let ok = s.parent_reference.is_none() && (unfiltered || scope.matches(s));
            last_idx = Some(idx);
            last_allowed = ok;
            ok
        } else {
            false
        };
        if !allowed {
            continue;
        }
        let time: f64 = row.get(0)?;
        if let Some(ms) = crate::time::date_time_clip(time)
            && let Some(slot) = slot_cache.slot(&time_zone, ms)
        {
            counts[slot] += 1;
        }
    }
    Ok(DashboardActiveHours {
        time_zone: time_zone.name().into(),
        counts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn slot_cache_respects_non_quarter_hour_fixed_offset_boundaries() {
        let tz: DashboardTimeZone = "+01:07".parse().unwrap();
        let mut cache = SlotCache::default();
        // 2026-06-07 is Sunday (weekday 0).
        // UTC 10:50 + 01:07 = local 11:57 -> slot 5 (10:00..12:00)
        // UTC 10:55 + 01:07 = local 12:02 -> slot 6 (12:00..14:00)
        let first = chrono::Utc
            .with_ymd_and_hms(2026, 6, 7, 10, 50, 0)
            .unwrap()
            .timestamp_millis();
        let second = chrono::Utc
            .with_ymd_and_hms(2026, 6, 7, 10, 55, 0)
            .unwrap()
            .timestamp_millis();
        assert_eq!(cache.slot(&tz, first), Some(5));
        assert_eq!(cache.slot(&tz, second), Some(6));
    }
}
