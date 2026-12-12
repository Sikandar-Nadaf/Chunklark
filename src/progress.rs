use crate::queue::MAX_WORKERS;
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Lane {
    pub total: usize,
    pub done: usize,
    pub active: usize,
    pub partial: f64,
    pub failed: usize,
}

// Interleave parts across lanes so the first batch starts all bars together.
// Each request has its own fraction because workers can overlap in a lane.
pub struct Tracker {
    pub lanes: Vec<Lane>,
    pub done: usize,
    fractions: Vec<f64>,
}

impl Tracker {
    pub fn new(total: usize, pending: &[usize]) -> Self {
        let n = total.min(MAX_WORKERS);
        let mut lanes = vec![Lane::default(); n];
        for i in 0..total {
            lanes[i % n].total += 1;
        }
        for lane in &mut lanes {
            lane.done = lane.total
        }
        for i in pending {
            lanes[i % n].done -= 1;
        }
        Self {
            lanes,
            done: total - pending.len(),
            fractions: vec![0.; total],
        }
    }
    fn lane(&mut self, i: usize) -> &mut Lane {
        let n = self.lanes.len();
        &mut self.lanes[i % n]
    }
    pub fn begin(&mut self, i: usize, retry: bool) {
        let lane = self.lane(i);
        if retry {
            lane.failed -= 1;
        }
        lane.active += 1;
    }
    pub fn received(&mut self, i: usize, fraction: f64) {
        let delta = fraction - self.fractions[i];
        self.fractions[i] = fraction;
        self.lane(i).partial += delta;
    }
    pub fn finish(&mut self, i: usize, ok: bool) {
        self.received(i, 0.);
        let lane = self.lane(i);
        lane.active -= 1;
        if lane.active == 0 {
            lane.partial = 0.;
        }
        if ok {
            lane.done += 1;
            self.done += 1;
        } else {
            lane.failed += 1;
        }
    }
}

#[test]
fn tracks_cached_overlapping_and_retried_parts() {
    let mut t = Tracker::new(17, &[0, 1, 8]);
    assert_eq!(t.done, 14);
    assert_eq!(t.lanes[0].done, 1);
    t.begin(0, false);
    t.begin(8, false);
    t.begin(1, false);
    t.received(0, 0.25);
    t.received(8, 0.5);
    assert_eq!(t.lanes[0].partial, 0.75);
    t.finish(8, true);
    t.finish(0, false);
    assert_eq!(t.lanes[0].failed, 1);
    assert_eq!(t.lanes[0].partial, 0.);
    t.begin(0, true);
    t.finish(0, true);
    t.finish(1, true);
    assert_eq!(t.done, 17);
    assert!(
        t.lanes
            .iter()
            .all(|l| l.done == l.total && l.failed == 0 && l.active == 0)
    );
}
