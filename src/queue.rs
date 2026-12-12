use anyhow::{Error, Result};
use std::{sync::Mutex, thread};

pub const MAX_WORKERS: usize = 8;

/// Drain each index once. Only the failed indices are eligible for the next round.
pub fn run(
    pending: Vec<usize>,
    running: impl Fn() -> bool + Sync,
    fetch: impl Fn(usize) -> Result<()> + Sync,
) -> Vec<(usize, Error)> {
    let workers = pending.len().min(MAX_WORKERS);
    let queue = Mutex::new(pending.into_iter());
    let failures = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while running() {
                    let Some(i) = queue.lock().unwrap().next() else {
                        break;
                    };
                    if let Err(error) = fetch(i) {
                        failures.lock().unwrap().push((i, error));
                    }
                }
            });
        }
    });
    failures.into_inner().unwrap()
}

#[test]
fn failures_do_not_block_other_parts() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let count = AtomicUsize::new(0);
    let failed = run(
        (0..30).collect(),
        || true,
        |i| {
            anyhow::ensure!(i != 8, "missing");
            count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        },
    );
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0, 8);
    assert_eq!(count.load(Ordering::Relaxed), 29);
}
