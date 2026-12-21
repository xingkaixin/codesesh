use super::{
    CompactCostFacts, CompactSessionSummary, CostFactsIndex, DashboardScope, SessionCostSummary,
    SessionModelCostFact,
};
use crate::{
    model::CostSource,
    session_list::{SessionTreeView, in_window},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(crate) enum FactsSource<'a> {
    None,
    Index(&'a CostFactsIndex),
    Compact(&'a CompactCostFacts),
}

pub(crate) enum ContributionModels<'a> {
    None,
    Single(&'a str, f64),
    Map(&'a BTreeMap<String, f64>),
}

pub(crate) enum ContributionModelCosts<'a> {
    None,
    Single(&'a str, f64, f64),
    Slice(&'a [SessionModelCostFact]),
}

pub(crate) struct ContributionRef<'a> {
    pub entry: usize,
    pub time: f64,
    pub has_usage: bool,
    pub messages: usize,
    pub tokens: f64,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_create: f64,
    pub models: ContributionModels<'a>,
    pub cost: f64,
    pub source: CostSource,
    pub model_costs: ContributionModelCosts<'a>,
}

struct SummaryMetrics<'a> {
    message_count: usize,
    untimed_message_count: usize,
    input_tokens: f64,
    output_tokens: f64,
    reasoning_tokens: f64,
    cache_read_tokens: f64,
    cache_create_tokens: f64,
    untimed_input_tokens: f64,
    untimed_output_tokens: f64,
    untimed_reasoning_tokens: f64,
    untimed_cache_read_tokens: f64,
    untimed_cache_create_tokens: f64,
    message_cost: f64,
    untimed_message_cost: f64,
    model_costs: &'a [SessionModelCostFact],
}

impl<'a> From<&'a SessionCostSummary> for SummaryMetrics<'a> {
    fn from(s: &'a SessionCostSummary) -> Self {
        Self {
            message_count: s.message_count,
            untimed_message_count: s.untimed_message_count,
            input_tokens: s.input_tokens,
            output_tokens: s.output_tokens,
            reasoning_tokens: s.reasoning_tokens,
            cache_read_tokens: s.cache_read_tokens,
            cache_create_tokens: s.cache_create_tokens,
            untimed_input_tokens: s.untimed_input_tokens,
            untimed_output_tokens: s.untimed_output_tokens,
            untimed_reasoning_tokens: s.untimed_reasoning_tokens,
            untimed_cache_read_tokens: s.untimed_cache_read_tokens,
            untimed_cache_create_tokens: s.untimed_cache_create_tokens,
            message_cost: s.message_cost,
            untimed_message_cost: s.untimed_message_cost,
            model_costs: &s.model_costs,
        }
    }
}

impl<'a> From<&'a CompactSessionSummary> for SummaryMetrics<'a> {
    fn from(s: &'a CompactSessionSummary) -> Self {
        Self {
            message_count: s.message_count,
            untimed_message_count: s.untimed_message_count,
            input_tokens: s.input_tokens,
            output_tokens: s.output_tokens,
            reasoning_tokens: s.reasoning_tokens,
            cache_read_tokens: s.cache_read_tokens,
            cache_create_tokens: s.cache_create_tokens,
            untimed_input_tokens: s.untimed_input_tokens,
            untimed_output_tokens: s.untimed_output_tokens,
            untimed_reasoning_tokens: s.untimed_reasoning_tokens,
            untimed_cache_read_tokens: s.untimed_cache_read_tokens,
            untimed_cache_create_tokens: s.untimed_cache_create_tokens,
            message_cost: s.message_cost,
            untimed_message_cost: s.untimed_message_cost,
            model_costs: &s.model_costs,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SessionTokenTotals {
    pub input_tokens: f64,
    pub output_tokens: f64,
    pub total_tokens: Option<f64>,
    pub cache_read_tokens: Option<f64>,
    pub cache_create_tokens: Option<f64>,
}

impl SessionTokenTotals {
    pub(crate) fn normalized(self) -> (f64, f64, f64, f64, f64) {
        let input = self.input_tokens.max(0.0);
        let out = self.output_tokens.max(0.0);
        let tokens = self.total_tokens.unwrap_or(input + out).max(0.0);
        let cache_read = self.cache_read_tokens.unwrap_or(0.0).max(0.0);
        let cache_create = self.cache_create_tokens.unwrap_or(0.0).max(0.0);
        (input, out, tokens, cache_read, cache_create)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SummaryTokenTotals {
    pub input_tokens: f64,
    pub output_tokens: f64,
    pub reasoning_tokens: f64,
    pub cache_read_tokens: f64,
    pub cache_create_tokens: f64,
    pub untimed_input_tokens: f64,
    pub untimed_output_tokens: f64,
    pub untimed_reasoning_tokens: f64,
    pub untimed_cache_read_tokens: f64,
    pub untimed_cache_create_tokens: f64,
}

impl SummaryMetrics<'_> {
    fn token_totals(&self) -> SummaryTokenTotals {
        SummaryTokenTotals {
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            reasoning_tokens: self.reasoning_tokens,
            cache_read_tokens: self.cache_read_tokens,
            cache_create_tokens: self.cache_create_tokens,
            untimed_input_tokens: self.untimed_input_tokens,
            untimed_output_tokens: self.untimed_output_tokens,
            untimed_reasoning_tokens: self.untimed_reasoning_tokens,
            untimed_cache_read_tokens: self.untimed_cache_read_tokens,
            untimed_cache_create_tokens: self.untimed_cache_create_tokens,
        }
    }
}

/// Returns `Some(includes_reasoning)` when the session cost summary reconciles
/// with the session head's token totals, or `None` when fallback `model_usage`
/// accounting should be used instead.
pub(crate) fn reconcile_tokens(
    session: SessionTokenTotals,
    summary: Option<SummaryTokenTotals>,
) -> Option<bool> {
    let (input, out, tokens, cache_read, cache_create) = session.normalized();
    summary.and_then(|s| {
        let matches = s.output_tokens == out;
        let with_reasoning = s.output_tokens + s.reasoning_tokens == out;
        if !(matches || with_reasoning)
            || s.input_tokens != input
            || s.cache_read_tokens != cache_read
            || s.cache_create_tokens != cache_create
            || s.input_tokens + out != tokens
            || s.untimed_input_tokens > 0.0
            || s.untimed_output_tokens > 0.0
            || s.untimed_reasoning_tokens > 0.0
            || s.untimed_cache_read_tokens > 0.0
            || s.untimed_cache_create_tokens > 0.0
        {
            None
        } else {
            Some(!matches && with_reasoning)
        }
    })
}

fn reconcile(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-8_f64.max(left.abs().max(right.abs()) * 1e-6)
}

#[allow(clippy::too_many_arguments)]
fn emit_bucket(
    entry: usize,
    time: f64,
    message_count: usize,
    model: Option<&str>,
    input_tokens: f64,
    output_tokens: f64,
    reasoning_tokens: f64,
    cache_read_tokens: f64,
    cache_create_tokens: f64,
    raw_cost: f64,
    bucket_cost_source: Option<&CostSource>,
    session_source: &CostSource,
    detailed_messages: bool,
    reasoning: Option<bool>,
    detailed_cost: bool,
    visit: &mut impl FnMut(ContributionRef<'_>),
) {
    let message_source = bucket_cost_source.unwrap_or(session_source).clone();
    let messages = if detailed_messages { message_count } else { 0 };
    let (input, output, tokens, cache_read, cache_create, models) =
        if let Some(includes_reasoning) = reasoning {
            let out = output_tokens
                + if includes_reasoning {
                    reasoning_tokens
                } else {
                    0.0
                };
            let total = input_tokens + out;
            let models = match model {
                Some(m) => ContributionModels::Single(m, total),
                None => ContributionModels::None,
            };
            (
                input_tokens,
                out,
                total,
                cache_read_tokens,
                cache_create_tokens,
                models,
            )
        } else {
            (0.0, 0.0, 0.0, 0.0, 0.0, ContributionModels::None)
        };
    let cost = if detailed_cost {
        raw_cost.max(0.0)
    } else {
        0.0
    };
    let model_costs = match model {
        Some(m) if cost > 0.0 => ContributionModelCosts::Single(
            m,
            cost,
            if message_source == CostSource::Recorded {
                cost
            } else {
                0.0
            },
        ),
        _ => ContributionModelCosts::None,
    };
    visit(ContributionRef {
        entry,
        time,
        has_usage: detailed_messages || reasoning.is_some(),
        messages,
        tokens,
        input,
        output,
        cache_read,
        cache_create,
        models,
        cost,
        source: message_source,
        model_costs,
    });
}

pub(crate) fn visit_contributions(
    tree: &SessionTreeView<'_>,
    scope: &DashboardScope,
    from: Option<f64>,
    to: f64,
    facts: FactsSource<'_>,
    mut visit: impl FnMut(ContributionRef<'_>),
) {
    let mut stack = Vec::new();
    for &entry in tree.entries {
        if !scope.matches(tree.sessions[entry]) {
            continue;
        }
        let fallback = tree.sessions[entry].time_updated;
        tree.visit_descendants(entry, &mut stack, |index| {
            let session = tree.sessions[index];
            let stats = &session.stats;
            let summary: Option<SummaryMetrics<'_>> = match facts {
                FactsSource::None => None,
                FactsSource::Index(idx) => idx
                    .sessions
                    .get(&session.reference)
                    .and_then(|f| f.summary.as_ref().map(SummaryMetrics::from)),
                FactsSource::Compact(compact) => compact
                    .sessions
                    .get(index)
                    .and_then(|f| f.summary.as_ref().map(SummaryMetrics::from)),
            };
            let source = stats.cost_source.clone().unwrap_or(CostSource::Recorded);
            let total = stats.total_cost.max(0.0);
            let detailed_cost = total > 0.0
                && summary.as_ref().is_some_and(|s| {
                    s.untimed_message_cost <= 1e-8 && reconcile(s.message_cost, total)
                });
            let detailed_messages = summary.as_ref().is_some_and(|s| {
                s.untimed_message_count == 0 && s.message_count == stats.message_count
            });
            let session_tokens = SessionTokenTotals {
                input_tokens: stats.total_input_tokens,
                output_tokens: stats.total_output_tokens,
                total_tokens: stats.total_tokens,
                cache_read_tokens: stats.total_cache_read_tokens,
                cache_create_tokens: stats.total_cache_create_tokens,
            };
            let (input, out, tokens, cache_read, cache_create) = session_tokens.normalized();
            let reasoning = reconcile_tokens(
                session_tokens,
                summary.as_ref().map(SummaryMetrics::token_totals),
            );
            match facts {
                FactsSource::None => {}
                FactsSource::Index(idx) => {
                    if let Some(session_facts) = idx.sessions.get(&session.reference) {
                        for message in session_facts.messages_in(from, to) {
                            emit_bucket(
                                entry,
                                message.time,
                                message.message_count,
                                message.model.as_deref(),
                                message.input_tokens,
                                message.output_tokens,
                                message.reasoning_tokens,
                                message.cache_read_tokens,
                                message.cache_create_tokens,
                                message.cost,
                                message.cost_source.as_ref(),
                                &source,
                                detailed_messages,
                                reasoning,
                                detailed_cost,
                                &mut visit,
                            );
                        }
                    }
                }
                FactsSource::Compact(compact) => {
                    if let Some(session_facts) = compact.sessions.get(index) {
                        for message in session_facts.messages_in(from, to) {
                            emit_bucket(
                                entry,
                                message.time,
                                message.message_count,
                                compact.model(message.model_id),
                                message.input_tokens,
                                message.output_tokens,
                                message.reasoning_tokens,
                                message.cache_read_tokens,
                                message.cache_create_tokens,
                                message.cost,
                                message.cost_source.as_ref(),
                                &source,
                                detailed_messages,
                                reasoning,
                                detailed_cost,
                                &mut visit,
                            );
                        }
                    }
                }
            }
            if !in_window(fallback, from, Some(to)) {
                return;
            }
            let messages = if !detailed_messages {
                stats.message_count
            } else {
                0
            };
            let (u_input, u_output, u_tokens, u_cache_read, u_cache_create, models) =
                if reasoning.is_none() {
                    let models = match &session.model_usage {
                        Some(m) if m.values().sum::<f64>() <= tokens => ContributionModels::Map(m),
                        _ => ContributionModels::None,
                    };
                    (input, out, tokens, cache_read, cache_create, models)
                } else {
                    (0.0, 0.0, 0.0, 0.0, 0.0, ContributionModels::None)
                };
            let cost = if detailed_cost { 0.0 } else { total };
            let model_costs = if cost > 0.0 {
                summary
                    .as_ref()
                    .filter(|s| {
                        let sum = s.model_costs.iter().map(|m| m.cost).sum::<f64>();
                        sum <= total || reconcile(sum, total)
                    })
                    .map(|s| ContributionModelCosts::Slice(s.model_costs))
                    .unwrap_or(ContributionModelCosts::None)
            } else {
                ContributionModelCosts::None
            };
            visit(ContributionRef {
                entry,
                time: fallback,
                has_usage: !detailed_messages || reasoning.is_none(),
                messages,
                tokens: u_tokens,
                input: u_input,
                output: u_output,
                cache_read: u_cache_read,
                cache_create: u_cache_create,
                models,
                cost,
                source,
                model_costs,
            });
        });
    }
}
