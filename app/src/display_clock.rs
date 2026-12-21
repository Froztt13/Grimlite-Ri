//! Display refresh clock (Windows DWM composition timing) for Frame Interpolation.
//!
//! Aligns SWF frames and interpolated picture cadence to real display VBlank timestamps
//! when running with fixed-refresh V-sync, reducing micro-stutter from timer drift.
//! Automatically backs off when mixed-refresh monitors disagree or when uneven refreshes
//! (VRR / G-Sync / FreeSync) are detected.

use std::time::{Duration, Instant};

/// Minimum interval between OS DWM timing queries to keep overhead negligible.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(50);

/// Maximum relative difference allowed between DWM's reported refresh period and the
/// window monitor's reported refresh period (5%).
const MONITOR_MATCH_TOLERANCE: f64 = 0.05;

/// Maximum phase error (as a fraction of the refresh period) considered steady fixed refresh.
const EVEN_PHASE_TOLERANCE: f64 = 0.15;

/// Consecutive uneven VBlank samples before temporarily backing off (VRR detection).
const UNEVEN_LIMIT: u32 = 3;

/// Initial and maximum exponential backoff durations after uneven refreshes are detected.
const BACKOFF_INITIAL: Duration = Duration::from_secs(10);
const BACKOFF_MAX: Duration = Duration::from_secs(300);

/// Maximum distance from a VBlank edge to snap a planned SWF frame start time.
const FRAME_SNAP_WINDOW: Duration = Duration::from_millis(3);

/// Small post-VBlank settle offset so SWF frames begin right after the display scanout edge.
const POST_VBLANK_MARGIN: Duration = Duration::from_micros(400);

/// One OS-reported VBlank timestamp and exact refresh period.
#[derive(Clone, Copy, Debug)]
pub struct VblankSample {
    pub vblank: Instant,
    pub period: Duration,
}

/// Tracks OS display refresh timing with automatic multi-monitor mismatch and VRR backoff.
pub struct DisplayClock {
    last_sample_at: Option<Instant>,
    last_sample: Option<VblankSample>,
    uneven_streak: u32,
    backoff: Duration,
    backoff_until: Option<Instant>,
    active_logged: bool,
    mismatch_logged: bool,
    error_logged: bool,
}

impl Default for DisplayClock {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayClock {
    pub fn new() -> Self {
        Self {
            last_sample_at: None,
            last_sample: None,
            uneven_streak: 0,
            backoff: Duration::ZERO,
            backoff_until: None,
            active_logged: false,
            mismatch_logged: false,
            error_logged: false,
        }
    }

    /// Queries the OS display clock (Windows DWM) if due, validates it against the window's
    /// monitor refresh interval, and returns `(last_vblank, exact_period)` when reliable.
    pub fn sync_refresh(
        &mut self,
        now: Instant,
        monitor_interval: Duration,
    ) -> Option<(Instant, Duration)> {
        if self.backoff_until.is_some_and(|until| now < until) {
            return None;
        }
        if self
            .last_sample_at
            .is_none_or(|t| now.duration_since(t) >= SAMPLE_INTERVAL)
        {
            self.last_sample_at = Some(now);
            match query_os_vblank(now) {
                Ok(Some(sample)) => {
                    self.ingest_sample(now, sample, monitor_interval);
                }
                Ok(None) => {
                    self.last_sample = None;
                }
                Err(err) => {
                    self.last_sample = None;
                    if !self.error_logged {
                        self.error_logged = true;
                        tracing::info!(
                            target: "ruffle_aqw_perf",
                            "Display clock: DWM composition timing unavailable ({err}); using player clock"
                        );
                    }
                }
            }
        }
        if self.backoff_until.is_some_and(|until| now < until) {
            return None;
        }
        let sample = self.last_sample?;
        if !periods_match(sample.period, monitor_interval) {
            return None;
        }
        Some((sample.vblank, sample.period))
    }

    /// Snaps a planned SWF frame wake time to start right after the nearest display VBlank
    /// when within [`FRAME_SNAP_WINDOW`], reducing drift between SWF frames and display refreshes.
    pub fn align_frame_due(
        &mut self,
        now: Instant,
        planned: Instant,
        monitor_interval: Duration,
    ) -> Instant {
        let Some((vblank, period)) = self.sync_refresh(now, monitor_interval) else {
            return planned;
        };
        snap_to_vblank(planned, vblank, period)
    }

    /// Feeds an explicit sample into the validation / VRR-detection state machine.
    pub fn ingest_sample(
        &mut self,
        now: Instant,
        sample: VblankSample,
        monitor_interval: Duration,
    ) -> bool {
        if sample.period.is_zero() || !periods_match(sample.period, monitor_interval) {
            self.last_sample = None;
            self.uneven_streak = 0;
            if !self.mismatch_logged {
                self.mismatch_logged = true;
                tracing::info!(
                    target: "ruffle_aqw_perf",
                    "Display clock: DWM refresh ({:.2} ms) does not match monitor ({:.2} ms); using player clock",
                    sample.period.as_secs_f64() * 1000.0,
                    monitor_interval.as_secs_f64() * 1000.0,
                );
            }
            return false;
        }
        self.mismatch_logged = false;

        if let Some(prev) = self.last_sample {
            let phase_err = vblank_phase_error_fraction(prev.vblank, sample.vblank, sample.period);
            if phase_err > EVEN_PHASE_TOLERANCE {
                self.uneven_streak = self.uneven_streak.saturating_add(1);
                if self.uneven_streak >= UNEVEN_LIMIT {
                    self.backoff = if self.backoff.is_zero() {
                        BACKOFF_INITIAL
                    } else {
                        (self.backoff * 2).min(BACKOFF_MAX)
                    };
                    self.backoff_until = Some(now + self.backoff);
                    self.last_sample = None;
                    self.uneven_streak = 0;
                    self.active_logged = false;
                    tracing::info!(
                        target: "ruffle_aqw_perf",
                        "Display clock: off for uneven refreshes (likely VRR); keeping player clock for {} s",
                        self.backoff.as_secs(),
                    );
                    return false;
                }
            } else {
                self.uneven_streak = 0;
                self.backoff = Duration::ZERO;
                self.backoff_until = None;
            }
        }

        self.last_sample = Some(sample);
        if !self.active_logged {
            self.active_logged = true;
            tracing::info!(
                target: "ruffle_aqw_perf",
                "Display clock: active (DWM refresh {:.2} ms / {:.1} Hz)",
                sample.period.as_secs_f64() * 1000.0,
                1.0 / sample.period.as_secs_f64(),
            );
        }
        true
    }
}

/// Computes the nearest refresh boundary strictly after `now` given an anchor `vblank` and `period`.
pub fn next_vblank_after(now: Instant, vblank: Instant, period: Duration) -> Instant {
    if period.is_zero() {
        return now;
    }
    let period_ns = period.as_nanos() as u64;
    if period_ns == 0 {
        return now;
    }
    if vblank > now {
        let ahead_ns = vblank.duration_since(now).as_nanos() as u64;
        let steps_back = ahead_ns / period_ns;
        vblank - Duration::from_nanos(steps_back * period_ns)
    } else {
        let behind_ns = now.duration_since(vblank).as_nanos() as u64;
        let steps_fwd = behind_ns / period_ns + 1;
        vblank + Duration::from_nanos(steps_fwd * period_ns)
    }
}

fn periods_match(a: Duration, b: Duration) -> bool {
    let a_s = a.as_secs_f64();
    let b_s = b.as_secs_f64();
    if a_s <= 0.0 || b_s <= 0.0 {
        return false;
    }
    ((a_s - b_s).abs() / b_s) <= MONITOR_MATCH_TOLERANCE
}

/// Returns how far `curr` deviates from an integer multiple of `period` relative to `prev`,
/// expressed as a fraction in `[0.0, 0.5]`.
fn vblank_phase_error_fraction(prev: Instant, curr: Instant, period: Duration) -> f64 {
    let p = period.as_secs_f64();
    if p <= 0.0 {
        return 0.0;
    }
    let delta = if curr >= prev {
        curr.duration_since(prev).as_secs_f64()
    } else {
        prev.duration_since(curr).as_secs_f64()
    };
    let cycles = delta / p;
    (cycles - cycles.round()).abs()
}

fn snap_to_vblank(planned: Instant, vblank: Instant, period: Duration) -> Instant {
    if period.is_zero() {
        return planned;
    }
    let next = next_vblank_after(planned, vblank, period);
    let prev = next.checked_sub(period);
    let next_dist = next.saturating_duration_since(planned);
    let prev_dist = prev.map_or(Duration::MAX, |p| planned.saturating_duration_since(p));
    let nearest = if prev_dist <= next_dist {
        prev.unwrap_or(next)
    } else {
        next
    };
    let dist = prev_dist.min(next_dist);
    if dist <= FRAME_SNAP_WINDOW {
        nearest + POST_VBLANK_MARGIN
    } else {
        planned
    }
}

#[cfg(windows)]
fn query_os_vblank(now: Instant) -> Result<Option<VblankSample>, String> {
    use windows_sys::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };

    let mut freq: i64 = 0;
    let mut qpc_now: i64 = 0;
    // SAFETY: plain out-pointers into stack-allocated integers.
    let ok_freq = unsafe { QueryPerformanceFrequency(&mut freq) };
    let ok_now = unsafe { QueryPerformanceCounter(&mut qpc_now) };
    if ok_freq == 0 || ok_now == 0 || freq <= 0 {
        return Err("QueryPerformanceCounter failed".to_string());
    }

    // SAFETY: `DWM_TIMING_INFO` is POD; `cbSize` must be set to its exact byte size.
    let mut info: DWM_TIMING_INFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<DWM_TIMING_INFO>() as u32;
    // SAFETY: passing null HWND queries the primary desktop composition timing per MSDN.
    let hr = unsafe { DwmGetCompositionTimingInfo(std::ptr::null_mut(), &mut info) };
    if hr < 0 {
        return Err(format!("HRESULT 0x{:08X}", hr as u32));
    }

    // Copy out of packed `DWM_TIMING_INFO` fields by value.
    let qpc_vblank = info.qpcVBlank;
    let qpc_refresh_period = info.qpcRefreshPeriod;
    if qpc_vblank == 0 || qpc_refresh_period == 0 {
        return Ok(None);
    }

    let freq_f = freq as f64;
    let period_secs = qpc_refresh_period as f64 / freq_f;
    // Reject implausible refresh periods (< 20 Hz or > 500 Hz).
    if !(1.0 / 500.0..=1.0 / 20.0).contains(&period_secs) {
        return Ok(None);
    }
    let period = Duration::from_secs_f64(period_secs);

    let qpc_now_u = qpc_now as u64;
    let vblank = if qpc_now_u >= qpc_vblank {
        let age_secs = (qpc_now_u - qpc_vblank) as f64 / freq_f;
        if age_secs > 1.0 {
            return Ok(None);
        }
        now.checked_sub(Duration::from_secs_f64(age_secs))
            .unwrap_or(now)
    } else {
        let ahead_secs = (qpc_vblank - qpc_now_u) as f64 / freq_f;
        if ahead_secs > 1.0 {
            return Ok(None);
        }
        now + Duration::from_secs_f64(ahead_secs)
    };

    Ok(Some(VblankSample { vblank, period }))
}

#[cfg(not(windows))]
fn query_os_vblank(_now: Instant) -> Result<Option<VblankSample>, String> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_mismatched_monitor_refresh_rate() {
        let now = Instant::now();
        let mut clock = DisplayClock::new();
        let sample = VblankSample {
            vblank: now,
            period: Duration::from_secs_f64(1.0 / 60.0),
        };
        let monitor_144 = Duration::from_secs_f64(1.0 / 144.0);
        assert!(!clock.ingest_sample(now, sample, monitor_144));
    }

    #[test]
    fn snaps_frame_deadline_within_window_and_leaves_far_deadlines_alone() {
        let base = Instant::now();
        let period = Duration::from_micros(16_667); // 60 Hz
        let vblank = base;

        // 1.5 ms before next VBlank -> snaps to next VBlank + POST_VBLANK_MARGIN
        let planned_near = base + period - Duration::from_micros(1_500);
        let snapped = snap_to_vblank(planned_near, vblank, period);
        assert_eq!(snapped, base + period + POST_VBLANK_MARGIN);

        // 8 ms from either edge (middle of refresh) -> untouched
        let planned_mid = base + Duration::from_millis(8);
        assert_eq!(snap_to_vblank(planned_mid, vblank, period), planned_mid);
    }

    #[test]
    fn backs_off_on_repeated_uneven_vrr_refreshes() {
        let base = Instant::now();
        let period = Duration::from_micros(16_667);
        let mut clock = DisplayClock::new();

        // Seed initial sample
        assert!(clock.ingest_sample(
            base,
            VblankSample {
                vblank: base,
                period
            },
            period
        ));

        // 3 consecutive samples with ~40% phase error trigger VRR backoff.
        let mut t = base;
        for step in 0..UNEVEN_LIMIT {
            t += Duration::from_micros(23_333); // 1.4x period
            let ok = clock.ingest_sample(
                t,
                VblankSample {
                    vblank: t,
                    period,
                },
                period,
            );
            if step + 1 < UNEVEN_LIMIT {
                assert!(ok);
            } else {
                assert!(!ok);
            }
        }
        assert!(clock.backoff_until.is_some());
        assert_eq!(clock.backoff, BACKOFF_INITIAL);
    }

    #[test]
    fn next_vblank_after_advances_strictly_past_now() {
        let base = Instant::now();
        let period = Duration::from_millis(16);
        let target = next_vblank_after(base + Duration::from_millis(35), base, period);
        assert_eq!(target, base + Duration::from_millis(48));
    }
}
