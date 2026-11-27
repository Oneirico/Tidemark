//! Work spread over the machine's cores (#77), with the standard library only
//! (ADR-0003 §2.4). Every result comes back in job order, whatever thread ran
//! it and whenever it finished: a run's output is the same on one core as on
//! sixteen, and adopters' baselines depend on that.
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many threads a run uses: `None` for one per core.
pub fn workers(threads: Option<NonZeroUsize>) -> usize {
    threads.or_else(|| std::thread::available_parallelism().ok()).map_or(1, NonZeroUsize::get)
}

/// `f(0)`, …, `f(jobs - 1)`, on up to `workers` threads, in job order. Each
/// thread takes the next job when it finishes one, so a slow job does not
/// hold up a fixed share of the others. One worker runs them here, in order.
pub fn ordered<R: Send>(jobs: usize, workers: usize, f: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let workers = workers.min(jobs);
    if workers <= 1 {
        return (0..jobs).map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let take = || {
        let mut done = Vec::new();
        loop {
            let job = next.fetch_add(1, Ordering::Relaxed);
            if job >= jobs {
                return done;
            }
            done.push((job, f(job)));
        }
    };
    let mut all: Vec<(usize, R)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers).map(|_| s.spawn(take)).collect();
        let mut all = Vec::with_capacity(jobs);
        for handle in handles {
            // A check that panicked has not answered: the run must not pass
            // on the others' results, so the panic goes on up as it would
            // have on one thread.
            match handle.join() {
                Ok(done) => all.extend(done),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        all
    });
    all.sort_unstable_by_key(|(job, _)| *job);
    all.into_iter().map(|(_, r)| r).collect()
}

/// `f` of each of `items`, in order, on up to `workers` threads, `chunk`
/// items to a job: enough that taking a job is cheap beside doing it.
pub fn map<T: Sync, R: Send>(items: &[T], chunk: usize, workers: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let chunk = chunk.max(1);
    let jobs = items.len().div_ceil(chunk);
    let done = ordered(jobs, workers, |job| items.iter().skip(job * chunk).take(chunk).map(&f).collect::<Vec<R>>());
    done.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_back_in_job_order_on_any_number_of_threads() {
        // The first job is the longest, so on more than one thread it finishes last.
        let slow_first = |i: usize| {
            let spin = if i == 0 { 2_000_000 } else { 10 };
            (0..spin).fold(i * 10, |acc, n: usize| std::hint::black_box(acc + n) - n)
        };
        let want: Vec<usize> = (0..50).map(|i| i * 10).collect();
        for workers in [1, 2, 7, 64] {
            assert_eq!(ordered(50, workers, slow_first), want, "{workers}");
        }
        assert!(ordered(0, 4, slow_first).is_empty());
    }

    #[test]
    fn a_map_keeps_the_items_order_whatever_the_chunk() {
        let items: Vec<u32> = (0..103).collect();
        let want: Vec<u32> = items.iter().map(|i| i * 3).collect();
        for (chunk, workers) in [(1, 4), (10, 3), (0, 2), (500, 8), (7, 1)] {
            assert_eq!(map(&items, chunk, workers, |i| i * 3), want, "{chunk} {workers}");
        }
    }

    #[test]
    fn one_thread_is_forced_and_none_means_every_core() {
        assert_eq!(workers(NonZeroUsize::new(1)), 1);
        assert!(workers(None) >= 1);
    }
}
