use crate::pricing::{PriceDependencies, Pricing};
use anyhow::Result;
use std::{
    collections::HashSet,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) fn worker_count(items: usize) -> usize {
    if items < 2 {
        return 1;
    }
    std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .clamp(1, 8)
        .min(items)
}

pub(crate) fn replay_price_dependencies(
    pricing: &Pricing,
    seen: &mut HashSet<String>,
    dependencies: PriceDependencies,
) {
    for model in dependencies.into_keys() {
        if seen.insert(model.clone()) {
            let _ = pricing.resolve(&model);
        }
    }
}

pub(crate) fn run_ordered<J, T, F>(
    jobs: Vec<J>,
    workers: usize,
    pricing: &Pricing,
    seen_models: &mut HashSet<String>,
    panic_label: &str,
    work: F,
) -> Result<Vec<T>>
where
    J: Send,
    T: Send,
    F: Fn(J) -> Result<T> + Sync,
{
    let total = jobs.len();
    if total == 0 {
        return Ok(Vec::new());
    }
    let worker_count = workers.min(total).max(1);
    let queue = Mutex::new(jobs.into_iter().enumerate());
    let failed = AtomicBool::new(false);
    let worker_outputs: Vec<_> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            handles.push(scope.spawn(|| {
                crate::pricing::capture_dependencies(|| {
                    let mut local = Vec::new();
                    while !failed.load(Ordering::Relaxed) {
                        let next = {
                            let mut guard = queue.lock().unwrap();
                            guard.next()
                        };
                        let Some((pos, job)) = next else {
                            break;
                        };
                        let result = work(job);
                        if result.is_err() {
                            failed.store(true, Ordering::Relaxed);
                        }
                        local.push((pos, result));
                    }
                    local
                })
            }));
        }
        handles
            .into_iter()
            .map(|handle| handle.join().expect(panic_label))
            .collect()
    });
    let mut ordered: Vec<Option<Result<T>>> = (0..total).map(|_| None).collect();
    for (local, dependencies) in worker_outputs {
        replay_price_dependencies(pricing, seen_models, dependencies);
        for (pos, result) in local {
            ordered[pos] = Some(result);
        }
    }
    let mut results = Vec::with_capacity(total);
    for result in ordered.into_iter().flatten() {
        results.push(result?);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::{run_ordered, worker_count};
    use crate::pricing::{Pricing, capture_dependencies};
    use anyhow::bail;
    use std::{
        collections::HashSet,
        sync::atomic::{AtomicUsize, Ordering},
        thread,
        time::Duration,
    };

    #[test]
    fn worker_count_clamps_bounds() {
        assert_eq!(worker_count(0), 1);
        assert_eq!(worker_count(1), 1);
        assert!((1..=2).contains(&worker_count(2)));
        assert!((1..=8).contains(&worker_count(64)));
    }

    #[test]
    fn run_ordered_preserves_input_index_order() {
        let pricing = Pricing::bundled();
        let mut seen_models = HashSet::new();
        let jobs = vec![30_u64, 5, 20, 1, 10];
        let results = run_ordered(jobs, 4, &pricing, &mut seen_models, "test worker", |ms| {
            thread::sleep(Duration::from_millis(ms));
            Ok(ms * 2)
        })
        .unwrap();
        assert_eq!(results, vec![60, 10, 40, 2, 20]);
    }

    #[test]
    fn run_ordered_handles_empty_jobs() {
        let pricing = Pricing::bundled();
        let mut seen_models = HashSet::new();
        let results: Vec<usize> = run_ordered(
            Vec::<usize>::new(),
            4,
            &pricing,
            &mut seen_models,
            "test worker",
            Ok,
        )
        .unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn run_ordered_propagates_first_error_by_input_index() {
        let pricing = Pricing::bundled();
        let mut seen_models = HashSet::new();
        let started = AtomicUsize::new(0);
        let jobs: Vec<usize> = (0..16).collect();
        let err = run_ordered(jobs, 4, &pricing, &mut seen_models, "test worker", |idx| {
            started.fetch_add(1, Ordering::Relaxed);
            match idx {
                1 => {
                    thread::sleep(Duration::from_millis(25));
                    bail!("err-1");
                }
                2 => {
                    bail!("err-2");
                }
                _ => {
                    thread::sleep(Duration::from_millis(15));
                    Ok(idx)
                }
            }
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "err-1");
        assert!(started.load(Ordering::Relaxed) < 16);
    }

    #[test]
    fn run_ordered_replays_pricing_dependencies_across_waves() {
        let pricing = Pricing::bundled();
        let mut seen_models = HashSet::new();
        let ((), deps) = capture_dependencies(|| {
            run_ordered(
                vec!["gpt-5", "claude-sonnet-4-5"],
                2,
                &pricing,
                &mut seen_models,
                "wave-1 worker",
                |model| {
                    let _ = pricing.resolve(model);
                    Ok(())
                },
            )
            .unwrap();
            run_ordered(
                vec!["gpt-5", "gpt-5-mini"],
                2,
                &pricing,
                &mut seen_models,
                "wave-2 worker",
                |model| {
                    let _ = pricing.resolve(model);
                    Ok(())
                },
            )
            .unwrap();
        });
        assert!(seen_models.contains("gpt-5"));
        assert!(seen_models.contains("claude-sonnet-4-5"));
        assert!(seen_models.contains("gpt-5-mini"));
        assert!(deps.contains_key("gpt-5"));
        assert!(deps.contains_key("claude-sonnet-4-5"));
        assert!(deps.contains_key("gpt-5-mini"));
    }
}
