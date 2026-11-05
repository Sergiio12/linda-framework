//! BBR-Inspired Bottleneck Bandwidth (`BtlBw`) & Round-Trip Propagation Time (`RTprop`)
//! Pacing & Congestion Controller (`bbr_pacing`, Cardwell et al. ACM Queue 2016).
//!
//! Pure-`std`, thread-safe (`Mutex` poison-safe) model-based congestion and RPC pacing engine
//! operating at Kleinrock's optimal operating point (`BDP = BtlBw * RTprop`) without bufferbloat.

use crate::architecture::DomainError;
use std::collections::VecDeque;
use std::sync::Mutex;

const BW_WINDOW_ROUNDS: usize = 10;
const PROBE_BW_GAINS_BPS: [u64; 8] = [
    12_500, 7_500, 10_000, 10_000, 10_000, 10_000, 10_000, 10_000,
];

/// Operating state of [`BbrPacingController`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BbrPhase {
    /// Exponential bandwidth discovery (`2.885x` gain until `BtlBw` plateaus for 3 rounds).
    Startup,
    /// Drains excess queue built during `Startup` (`0.35x` pacing gain until inflight <= BDP).
    Drain,
    /// Steady-state cyclic bandwidth probing (`1.25x`, `0.75x`, `1.0x`...).
    ProbeBw,
    /// Periodic minimum-RTT refresh when `RTprop` has not updated within `rtprop_window_ms`.
    ProbeRtt,
}

/// Live pacing & congestion-window telemetry snapshot emitted by [`BbrPacingController`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BbrSnapshot {
    pub phase: BbrPhase,
    /// Windowed maximum bottleneck bandwidth in bytes/second.
    pub btl_bw_bytes_per_sec: u64,
    /// Windowed minimum round-trip propagation time in microseconds.
    pub rt_prop_us: u64,
    /// Bandwidth-Delay Product (`BtlBw * RTprop`) in bytes.
    pub bdp_bytes: u64,
    /// Target congestion window (`cwnd`) in bytes.
    pub target_cwnd_bytes: u64,
    /// Recommended inter-quantum pacing interval in microseconds for a `quantum_bytes` payload.
    pub pacing_interval_us: u64,
}

#[derive(Clone, Debug)]
struct BbrInner {
    phase: BbrPhase,
    bw_samples: VecDeque<(u64, u64)>,
    rt_prop_us: u64,
    rt_prop_stamp_ms: u64,
    has_sample: bool,
    round_count: u64,
    full_bw_baseline: u64,
    full_bw_plateau_rounds: u8,
    cycle_idx: usize,
}

impl BbrInner {
    fn max_btl_bw(&self, quantum_bytes: u64, rt_prop_us: u64) -> u64 {
        self.bw_samples
            .iter()
            .map(|&(_, bw)| bw)
            .max()
            .unwrap_or_else(|| {
                ((u128::from(quantum_bytes) * 4 * 1_000_000) / u128::from(rt_prop_us.max(1))) as u64
            })
    }

    fn to_snapshot(&self, quantum_bytes: u64) -> BbrSnapshot {
        let rt_us = self.rt_prop_us.max(1);
        let btl_bw = self.max_btl_bw(quantum_bytes, rt_us).max(1);
        let bdp_bytes = ((u128::from(btl_bw) * u128::from(rt_us)) / 1_000_000)
            .max(u128::from(quantum_bytes * 2)) as u64;

        let (pacing_gain_bps, cwnd_gain_bps) = match self.phase {
            BbrPhase::Startup => (28_850u64, 28_850u64),
            BbrPhase::Drain => (3_466u64, 20_000u64),
            BbrPhase::ProbeBw => (PROBE_BW_GAINS_BPS[self.cycle_idx % 8], 20_000u64),
            BbrPhase::ProbeRtt => (10_000u64, 5_000u64),
        };

        let target_cwnd_bytes = ((u128::from(bdp_bytes) * u128::from(cwnd_gain_bps)) / 10_000)
            .max(u128::from(quantum_bytes * 4)) as u64;
        let effective_bw = ((u128::from(btl_bw) * u128::from(pacing_gain_bps)) / 10_000).max(1);
        let pacing_interval_us =
            ((u128::from(quantum_bytes) * 1_000_000) / effective_bw).max(1) as u64;

        BbrSnapshot {
            phase: self.phase,
            btl_bw_bytes_per_sec: btl_bw,
            rt_prop_us: rt_us,
            bdp_bytes,
            target_cwnd_bytes,
            pacing_interval_us,
        }
    }
}

/// Thread-safe BBR congestion window and RPC pacing controller.
#[derive(Debug)]
pub struct BbrPacingController {
    initial_rtt_us: u64,
    rtprop_window_ms: u64,
    quantum_bytes: u64,
    inner: Mutex<BbrInner>,
}

impl BbrPacingController {
    /// Creates a new [`BbrPacingController`] with `initial_rtt_us` (`50..=30_000_000`),
    /// `rtprop_window_ms` (`500..=600_000`, default `10_000`), and `quantum_bytes` (`256..=1_048_576`).
    pub fn new(
        initial_rtt_us: u64,
        rtprop_window_ms: u64,
        quantum_bytes: u64,
    ) -> Result<Self, DomainError> {
        if !(50..=30_000_000).contains(&initial_rtt_us) {
            return Err(DomainError::validation(
                "invalid_bbr_initial_rtt",
                "initial_rtt_us must be in 50..=30_000_000 microseconds",
            ));
        }
        if !(500..=600_000).contains(&rtprop_window_ms) {
            return Err(DomainError::validation(
                "invalid_bbr_rtprop_window",
                "rtprop_window_ms must be in 500..=600_000 milliseconds",
            ));
        }
        if !(256..=1_048_576).contains(&quantum_bytes) {
            return Err(DomainError::validation(
                "invalid_bbr_quantum",
                "quantum_bytes must be in 256..=1_048_576 bytes",
            ));
        }
        Ok(Self {
            initial_rtt_us,
            rtprop_window_ms,
            quantum_bytes,
            inner: Mutex::new(BbrInner {
                phase: BbrPhase::Startup,
                bw_samples: VecDeque::with_capacity(BW_WINDOW_ROUNDS + 1),
                rt_prop_us: initial_rtt_us,
                rt_prop_stamp_ms: 0,
                has_sample: false,
                round_count: 0,
                full_bw_baseline: 0,
                full_bw_plateau_rounds: 0,
                cycle_idx: 0,
            }),
        })
    }

    /// Configured initial RTT estimate in microseconds.
    #[must_use]
    pub const fn initial_rtt_us(&self) -> u64 {
        self.initial_rtt_us
    }

    /// Feeds an acknowledged delivery sample (`delivered_bytes` over `interval_us`, observed
    /// `rtt_us`, current `inflight_bytes`, at monotonic `now_ms`) and returns the updated [`BbrSnapshot`].
    pub fn on_ack_sample(
        &self,
        delivered_bytes: u64,
        interval_us: u64,
        rtt_us: u64,
        inflight_bytes: u64,
        now_ms: u64,
    ) -> Result<BbrSnapshot, DomainError> {
        if interval_us == 0 || rtt_us == 0 {
            return Err(DomainError::validation(
                "invalid_bbr_sample",
                "interval_us and rtt_us must be strictly positive",
            ));
        }
        let delivery_rate =
            ((u128::from(delivered_bytes) * 1_000_000) / u128::from(interval_us)) as u64;

        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.round_count = guard.round_count.saturating_add(1);
        let round = guard.round_count;

        guard.bw_samples.push_back((round, delivery_rate));
        while guard.bw_samples.len() > BW_WINDOW_ROUNDS {
            guard.bw_samples.pop_front();
        }

        let rtprop_expired = guard.has_sample
            && now_ms.saturating_sub(guard.rt_prop_stamp_ms) > self.rtprop_window_ms;
        if !guard.has_sample || rtt_us <= guard.rt_prop_us || rtprop_expired {
            guard.rt_prop_us = rtt_us;
            guard.rt_prop_stamp_ms = now_ms;
        }
        let was_first = !guard.has_sample;
        guard.has_sample = true;

        if rtprop_expired && !was_first {
            guard.phase = BbrPhase::ProbeRtt;
            return Ok(guard.to_snapshot(self.quantum_bytes));
        }

        let btl_bw = guard.max_btl_bw(self.quantum_bytes, guard.rt_prop_us);
        let bdp = ((u128::from(btl_bw) * u128::from(guard.rt_prop_us)) / 1_000_000) as u64;

        match guard.phase {
            BbrPhase::Startup => {
                // Require >= 25% bandwidth growth to reset the full-pipe plateau counter
                if btl_bw >= guard.full_bw_baseline.saturating_mul(5) / 4
                    && guard.full_bw_baseline < btl_bw
                {
                    guard.full_bw_baseline = btl_bw;
                    guard.full_bw_plateau_rounds = 0;
                } else {
                    guard.full_bw_plateau_rounds = guard.full_bw_plateau_rounds.saturating_add(1);
                    if guard.full_bw_plateau_rounds >= 3 {
                        guard.phase = if inflight_bytes > bdp {
                            BbrPhase::Drain
                        } else {
                            BbrPhase::ProbeBw
                        };
                    }
                }
            }
            BbrPhase::Drain => {
                if inflight_bytes <= bdp {
                    guard.phase = BbrPhase::ProbeBw;
                    guard.cycle_idx = 0;
                }
            }
            BbrPhase::ProbeBw => {
                guard.cycle_idx = (guard.cycle_idx + 1) % 8;
            }
            BbrPhase::ProbeRtt => {
                if inflight_bytes <= bdp.max(self.quantum_bytes * 4) {
                    guard.phase = BbrPhase::ProbeBw;
                    guard.cycle_idx = 0;
                }
            }
        }

        Ok(guard.to_snapshot(self.quantum_bytes))
    }

    /// Reads the current [`BbrSnapshot`] without mutating state.
    #[must_use]
    pub fn snapshot(&self) -> BbrSnapshot {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .to_snapshot(self.quantum_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bbr_estimates_btlbw_rtprop_bdp_and_transitions_startup_drain_probebw() {
        let bbr = BbrPacingController::new(20_000, 10_000, 16_384).expect("valid bbr");
        assert_eq!(bbr.snapshot().phase, BbrPhase::Startup);

        // Ramp bandwidth during Startup (10 MB/s -> 40 MB/s -> 100 MB/s)
        bbr.on_ack_sample(100_000, 10_000, 10_000, 500_000, 100)
            .unwrap();
        bbr.on_ack_sample(400_000, 10_000, 10_000, 800_000, 110)
            .unwrap();
        bbr.on_ack_sample(1_000_000, 10_000, 10_000, 2_500_000, 120)
            .unwrap();

        // Plateau at 100 MB/s for 3 consecutive rounds with high inflight -> transitions Startup -> Drain
        bbr.on_ack_sample(1_000_000, 10_000, 10_500, 2_500_000, 130)
            .unwrap();
        bbr.on_ack_sample(1_000_000, 10_000, 10_500, 2_500_000, 140)
            .unwrap();
        let drained = bbr
            .on_ack_sample(1_000_000, 10_000, 10_500, 2_500_000, 150)
            .unwrap();
        assert_eq!(drained.phase, BbrPhase::Drain);
        assert_eq!(drained.btl_bw_bytes_per_sec, 100_000_000);
        assert_eq!(drained.rt_prop_us, 10_000);
        assert_eq!(drained.bdp_bytes, 1_000_000); // 100 MB/s * 10ms = 1 MB BDP

        // Once inflight drops <= BDP (900 KB <= 1 MB), transitions Drain -> ProbeBw!
        let steady = bbr
            .on_ack_sample(1_000_000, 10_000, 10_200, 900_000, 160)
            .unwrap();
        assert_eq!(steady.phase, BbrPhase::ProbeBw);
        assert!(steady.pacing_interval_us > 0);
    }

    #[test]
    fn bbr_enters_probertt_after_rtprop_expiry_and_validates_bounds() {
        assert!(BbrPacingController::new(5, 10_000, 4096).is_err());
        assert!(BbrPacingController::new(10_000, 100, 4096).is_err());
        assert!(BbrPacingController::new(10_000, 10_000, 64).is_err());

        let bbr = BbrPacingController::new(15_000, 2_000, 4_096).unwrap();
        bbr.on_ack_sample(500_000, 10_000, 12_000, 400_000, 1_000)
            .unwrap();

        // Advance past rtprop_window_ms (1_000 + 2_500 > 2_000) without lower RTT -> ProbeRtt!
        let probe = bbr
            .on_ack_sample(500_000, 10_000, 18_000, 400_000, 3_600)
            .unwrap();
        assert_eq!(probe.phase, BbrPhase::ProbeRtt);
        assert_eq!(probe.rt_prop_us, 18_000);
    }
}
