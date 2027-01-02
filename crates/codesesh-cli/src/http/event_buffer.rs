use axum::response::sse::Event;
use codesesh_core::wire::{
    AgentScanPhase, BackfillPhase, PricingHistoryStatus, ScanCompleteness, ScanPhase,
};
use std::collections::VecDeque;
use tokio::sync::OwnedSemaphorePermit;

const MAX_CRITICAL_FRAMES: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    Connected,
    SessionsUpdated,
    Resync,
    Status,
}

struct Frame {
    kind: FrameKind,
    event: Event,
    critical: bool,
}

#[derive(PartialEq)]
pub(super) struct AgentMilestone {
    pub name: String,
    pub status: AgentScanPhase,
    pub error: Option<String>,
    pub completeness: Option<ScanCompleteness>,
    pub source_failure_count: Option<u64>,
    pub source_failure_summary: Option<String>,
}

#[derive(PartialEq)]
pub(super) struct PartialMilestone {
    pub name: String,
    pub completeness: ScanCompleteness,
    pub source_failure_count: Option<u64>,
    pub source_failure_summary: Option<String>,
}

#[derive(PartialEq)]
pub(super) struct StatusMilestone {
    pub pricing_history: Option<PricingHistoryStatus>,
    pub active: bool,
    pub phase: ScanPhase,
    pub total_agents: usize,
    pub pending_agents: Vec<String>,
    pub scanning_agents: Vec<String>,
    pub completed_agents: Vec<String>,
    pub agent_statuses: Vec<AgentMilestone>,
    pub backfill_active: bool,
    pub backfill_current_agent: Option<String>,
    pub backfill_pending_agents: Vec<String>,
    pub backfill_completed_agents: Vec<String>,
    pub backfill_failed_agents: Vec<String>,
    pub backfill_progress_phase: Option<BackfillPhase>,
    pub backfill_partial_agents: Vec<PartialMilestone>,
}

pub struct Buffer {
    frames: VecDeque<Frame>,
    replaceable: bool,
    last_milestone: Option<StatusMilestone>,
    critical: usize,
    pending_resync: bool,
    pub closed: bool,
    pub overflow: bool,
    permit: Option<OwnedSemaphorePermit>,
}

impl Buffer {
    pub fn new(permit: OwnedSemaphorePermit) -> Self {
        Self {
            frames: VecDeque::new(),
            replaceable: false,
            last_milestone: None,
            critical: 0,
            pending_resync: false,
            closed: false,
            overflow: false,
            permit: Some(permit),
        }
    }

    pub fn connected(&mut self, revision: u64) {
        if self.closed {
            return;
        }
        let payload = format!(
            r#"{{"timestamp":{},"revision":{revision}}}"#,
            chrono::Utc::now().timestamp_millis()
        );
        self.frames.push_back(Frame {
            kind: FrameKind::Connected,
            event: frame("connected", payload),
            critical: true,
        });
        self.critical += 1;
    }

    /// Returns `true` when the client is already in or entering lagged resync mode,
    /// avoiding session-head serialization while the client is stalled.
    pub fn try_coalesce_resync(&mut self, revision: u64) -> bool {
        if self.closed {
            return true;
        }
        if self.pending_resync {
            self.update_resync_frame(revision);
            return true;
        }
        let projected_critical = self.critical + usize::from(self.replaceable);
        if projected_critical >= MAX_CRITICAL_FRAMES {
            self.enter_resync(revision);
            return true;
        }
        false
    }

    pub fn sessions_updated(&mut self, revision: u64, payload: String) {
        if self.closed {
            return;
        }
        if self.pending_resync {
            self.update_resync_frame(revision);
            return;
        }
        if !self.freeze() || self.critical >= MAX_CRITICAL_FRAMES {
            self.enter_resync(revision);
            return;
        }
        self.frames.push_back(Frame {
            kind: FrameKind::SessionsUpdated,
            event: frame("sessions-updated", payload),
            critical: true,
        });
        self.critical += 1;
    }

    pub fn resync(&mut self, revision: u64) {
        self.enter_resync(revision);
    }

    pub fn status(&mut self, milestone: StatusMilestone, payload: String) {
        if self.closed {
            return;
        }
        if self.last_milestone.as_ref() != Some(&milestone) {
            self.last_milestone = Some(milestone);
            if self.replaceable {
                if self.critical >= MAX_CRITICAL_FRAMES && !self.evict_oldest_status() {
                    if let Some(last) = self.frames.back_mut() {
                        last.event = frame("scan-status", payload);
                        return;
                    }
                } else if let Some(last) = self.frames.back_mut() {
                    last.critical = true;
                    self.critical += 1;
                }
                self.replaceable = false;
            }
            if self.critical >= MAX_CRITICAL_FRAMES && !self.evict_oldest_status() {
                self.frames.push_back(Frame {
                    kind: FrameKind::Status,
                    event: frame("scan-status", payload),
                    critical: false,
                });
                self.replaceable = true;
                return;
            }
            self.frames.push_back(Frame {
                kind: FrameKind::Status,
                event: frame("scan-status", payload),
                critical: true,
            });
            self.critical += 1;
        } else if self.replaceable {
            if let Some(last) = self.frames.back_mut() {
                last.event = frame("scan-status", payload);
            } else {
                self.frames.push_back(Frame {
                    kind: FrameKind::Status,
                    event: frame("scan-status", payload),
                    critical: false,
                });
            }
        } else {
            self.frames.push_back(Frame {
                kind: FrameKind::Status,
                event: frame("scan-status", payload),
                critical: false,
            });
            self.replaceable = true;
        }
    }

    fn freeze(&mut self) -> bool {
        if self.replaceable {
            if self.critical >= MAX_CRITICAL_FRAMES {
                return false;
            }
            if let Some(last) = self.frames.back_mut() {
                last.critical = true;
                self.critical += 1;
            }
            self.replaceable = false;
        }
        !self.closed
    }

    fn evict_oldest_status(&mut self) -> bool {
        let Some(index) = self
            .frames
            .iter()
            .position(|entry| entry.kind == FrameKind::Status && entry.critical)
        else {
            return false;
        };
        if let Some(removed) = self.frames.remove(index) {
            self.critical -= usize::from(removed.critical);
            return true;
        }
        false
    }

    fn enter_resync(&mut self, revision: u64) {
        if self.closed {
            return;
        }
        // Collapse accumulated deltas into one server-directed resync while preserving latest scan-status.
        let latest_status = self
            .frames
            .drain(..)
            .filter(|entry| entry.kind == FrameKind::Status)
            .last()
            .map(|mut entry| {
                entry.critical = true;
                entry
            });
        self.critical = 0;
        self.replaceable = false;
        if let Some(status) = latest_status {
            self.frames.push_back(status);
            self.critical += 1;
        }
        self.frames.push_back(Frame {
            kind: FrameKind::Resync,
            event: resync_event(revision),
            critical: true,
        });
        self.critical += 1;
        self.pending_resync = true;
    }

    fn update_resync_frame(&mut self, revision: u64) {
        if let Some(entry) = self
            .frames
            .iter_mut()
            .rev()
            .find(|entry| entry.kind == FrameKind::Resync)
        {
            entry.event = resync_event(revision);
        }
    }

    pub fn pop(&mut self) -> Option<Event> {
        let frame = self.frames.pop_front()?;
        self.critical -= usize::from(frame.critical);
        if frame.kind == FrameKind::Resync {
            self.pending_resync = false;
        }
        if self.frames.is_empty() {
            self.replaceable = false;
        }
        Some(frame.event)
    }

    pub fn fail(&mut self) {
        self.close();
        self.overflow = true;
    }

    pub fn close(&mut self) {
        self.frames.clear();
        self.replaceable = false;
        self.critical = 0;
        self.pending_resync = false;
        self.closed = true;
        self.permit.take();
    }
}

fn frame(name: &str, data: String) -> Event {
    Event::default().event(name).data(data)
}

fn resync_event(revision: u64) -> Event {
    let payload = format!(
        r#"{{"timestamp":{},"revision":{revision},"resync":true}}"#,
        chrono::Utc::now().timestamp_millis()
    );
    frame("connected", payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::to_bytes,
        response::{IntoResponse, Sse},
    };
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    async fn render_event(event: Event) -> String {
        let response = Sse::new(async_stream::stream! {
            yield Ok::<_, std::convert::Infallible>(event);
        })
        .into_response();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn lagged_burst_collapses_into_single_resync_without_killing_stream() {
        let sem = Arc::new(Semaphore::new(1));
        let mut buffer = Buffer::new(sem.try_acquire_owned().unwrap());
        buffer.connected(1);

        let mut coalesced = 0usize;
        for rev in 2..=161u64 {
            if buffer.try_coalesce_resync(rev) {
                coalesced += 1;
            } else {
                buffer.sessions_updated(rev, format!(r#"{{"revision":{rev}}}"#));
            }
        }

        assert!(!buffer.closed);
        assert!(!buffer.overflow);
        assert!(coalesced > 90);
        assert_eq!(buffer.frames.len(), 1);
        assert!(buffer.pending_resync);

        let event = buffer.pop().expect("resync frame");
        let rendered = render_event(event).await;
        assert!(rendered.contains("event: connected"));
        assert!(rendered.contains(r#""revision":161"#));
        assert!(rendered.contains(r#""resync":true"#));
        assert!(!buffer.pending_resync);

        // Once the resync frame is drained, normal incremental updates resume.
        assert!(!buffer.try_coalesce_resync(162));
        buffer.sessions_updated(162, r#"{"revision":162}"#.into());
        assert_eq!(buffer.frames.len(), 1);
        let next = buffer.pop().expect("next sessions-updated");
        let next_rendered = render_event(next).await;
        assert!(next_rendered.contains("event: sessions-updated"));
        assert!(next_rendered.contains(r#""revision":162"#));
    }
}
