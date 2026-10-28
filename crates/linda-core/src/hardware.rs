//! Software–firmware–hardware topology inspection, cache-line false-sharing
//! isolation (`CachePadded<T>`), and deterministic runtime/pool auto-tuning
//! (`HardwareProfile`, `RuntimeTuningPlan`) optimized for Windows 10, Linux,
//! and macOS without `unsafe` blocks or external dependencies.

use std::fmt;
use std::fs;
use std::ops::{Deref, DerefMut};

/// Architectural L1/L2 coherence line size in bytes for the target CPU.
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "powerpc64",
    target_arch = "s390x"
))]
pub const CACHE_LINE_BYTES: usize = 128;

/// Architectural L1/L2 coherence line size in bytes for the target CPU.
#[cfg(not(any(
    target_arch = "aarch64",
    target_arch = "powerpc64",
    target_arch = "s390x"
)))]
pub const CACHE_LINE_BYTES: usize = 64;

/// Pads and aligns `T` to a full CPU cache line to prevent MESI/MOESI false
/// sharing when distinct threads contend on adjacent atomic counters.
#[cfg_attr(
    any(
        target_arch = "aarch64",
        target_arch = "powerpc64",
        target_arch = "s390x"
    ),
    repr(align(128))
)]
#[cfg_attr(
    not(any(
        target_arch = "aarch64",
        target_arch = "powerpc64",
        target_arch = "s390x"
    )),
    repr(align(64))
)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct CachePadded<T> {
    value: T,
}

impl<T> CachePadded<T> {
    /// Wraps `value` in a cache-line-aligned container.
    pub const fn new(value: T) -> Self {
        Self { value }
    }

    /// Consumes the wrapper and returns the inner value.
    pub fn into_inner(self) -> T {
        self.value
    }
}

impl<T> Deref for CachePadded<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl<T> DerefMut for CachePadded<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.value
    }
}

impl<T> From<T> for CachePadded<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: fmt::Debug> fmt::Debug for CachePadded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("CachePadded").field(&self.value).finish()
    }
}

/// Primary execution profile of a Linda service, used to size thread and SQL pools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadKind {
    /// Compute-heavy handlers (cryptography, compression, encoding).
    CpuBound,
    /// Network and database-heavy async handlers (typical REST + SQL microservice).
    MixedWebSql,
    /// High-fanout async I/O gateway or event relay.
    IoBound,
    /// Constrained edge device, embedded controller, or low-RAM container.
    EmbeddedEdge,
}

/// Detected host CPU, cache-line, memory, and operating-system characteristics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareProfile {
    pub logical_cores: usize,
    pub arch: &'static str,
    pub os: &'static str,
    pub family: &'static str,
    pub pointer_width_bits: usize,
    pub cache_line_bytes: usize,
    pub total_memory_mib: Option<u64>,
    pub l1d_cache_kib: Option<u32>,
    pub cpu_brand: Option<String>,
    pub is_windows_nt: bool,
}

impl HardwareProfile {
    /// Probes the current machine using OS-safe `std` primitives, Windows 10
    /// processor environment variables, and Linux sysfs/procfs when present.
    pub fn detect() -> Self {
        let logical_cores = std::thread::available_parallelism()
            .map(usize::from)
            .ok()
            .or_else(|| {
                std::env::var("NUMBER_OF_PROCESSORS")
                    .ok()
                    .and_then(|v| v.trim().parse::<usize>().ok())
            })
            .unwrap_or(1)
            .max(1);

        let is_windows_nt = cfg!(windows)
            || std::env::var("OS")
                .map(|v| v.eq_ignore_ascii_case("Windows_NT"))
                .unwrap_or(false);

        let total_memory_mib = std::env::var("LINDA_HARDWARE_MEMORY_MIB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .or_else(read_linux_meminfo_mib);

        let l1d_cache_kib = read_linux_l1d_kib();
        let cpu_brand = std::env::var("PROCESSOR_IDENTIFIER")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(read_linux_cpu_brand);

        Self {
            logical_cores,
            arch: std::env::consts::ARCH,
            os: std::env::consts::OS,
            family: std::env::consts::FAMILY,
            pointer_width_bits: usize::BITS as usize,
            cache_line_bytes: CACHE_LINE_BYTES,
            total_memory_mib,
            l1d_cache_kib,
            cpu_brand,
            is_windows_nt,
        }
    }

    /// Computes deterministic thread-pool and database-pool sizing parameters
    /// tailored to this hardware topology and `workload`.
    pub fn recommend_tuning(&self, workload: WorkloadKind) -> RuntimeTuningPlan {
        let cores = self.logical_cores.max(1);
        let low_memory = self.total_memory_mib.is_some_and(|mib| mib <= 1024);

        let (tokio_workers, blocking_threads, raw_sql_max) = match workload {
            WorkloadKind::EmbeddedEdge => (
                cores.clamp(1, 2),
                (cores * 2).clamp(2, 8),
                (cores as u32 + 2).clamp(2, 6),
            ),
            WorkloadKind::CpuBound => (
                cores,
                (cores * 2).clamp(4, 32),
                ((cores as u32) + 2).clamp(4, 16),
            ),
            WorkloadKind::MixedWebSql => (
                cores,
                (cores * 4).clamp(8, 128),
                // Classic OLTP sizing: (2 * cores) + 4 effective I/O queues.
                ((cores as u32) * 2 + 4).clamp(6, 64),
            ),
            WorkloadKind::IoBound => (
                cores,
                (cores * 8).clamp(16, 256),
                ((cores as u32) * 3 + 4).clamp(8, 96),
            ),
        };

        let sql_pool_max_connections = if low_memory {
            raw_sql_max.min(8)
        } else {
            raw_sql_max
        };
        let sql_pool_min_connections = (sql_pool_max_connections / 4).max(1);

        let mut notes = Vec::new();
        if self.is_windows_nt {
            notes.push("Windows 10/11 IOCP async reactor detected; enable SQLite WAL + 5s busy_timeout on NTFS.");
        }
        if low_memory {
            notes.push("Memory <= 1024 MiB: capped SQL pool max_connections to preserve resident footprint.");
        }
        notes.push(
            "Align hot cross-thread atomics with `CachePadded<T>` to avoid L1/L2 false sharing.",
        );

        RuntimeTuningPlan {
            workload,
            tokio_worker_threads: tokio_workers,
            tokio_max_blocking_threads: blocking_threads,
            sql_pool_max_connections,
            sql_pool_min_connections,
            sqlite_wal_recommended: true,
            http_keepalive_secs: if workload == WorkloadKind::EmbeddedEdge {
                30
            } else {
                75
            },
            notes,
        }
    }
}

/// Hardware-derived concurrency and connection-pool sizing plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeTuningPlan {
    pub workload: WorkloadKind,
    pub tokio_worker_threads: usize,
    pub tokio_max_blocking_threads: usize,
    pub sql_pool_max_connections: u32,
    pub sql_pool_min_connections: u32,
    pub sqlite_wal_recommended: bool,
    pub http_keepalive_secs: u64,
    pub notes: Vec<&'static str>,
}

fn read_linux_meminfo_mib() -> Option<u64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kib_str = rest.split_whitespace().next()?;
            let kib: u64 = kib_str.parse().ok()?;
            return Some(kib / 1024);
        }
    }
    None
}

fn read_linux_l1d_kib() -> Option<u32> {
    let raw = fs::read_to_string("/sys/devices/system/cpu/cpu0/cache/index0/size").ok()?;
    let trimmed = raw.trim();
    let digits = trimmed.strip_suffix('K').unwrap_or(trimmed);
    digits.parse::<u32>().ok()
}

fn read_linux_cpu_brand() -> Option<String> {
    let text = fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in text.lines() {
        if let Some((key, val)) = line.split_once(':') {
            if key.trim() == "model name" {
                let brand = val.trim();
                if !brand.is_empty() {
                    return Some(brand.to_owned());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, size_of};
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn cache_padded_enforces_architectural_cache_line_alignment() {
        assert!(align_of::<CachePadded<AtomicU64>>() >= CACHE_LINE_BYTES);
        assert!(size_of::<CachePadded<AtomicU64>>() >= CACHE_LINE_BYTES);

        let padded = CachePadded::new(AtomicU64::new(41));
        padded.fetch_add(1, Ordering::AcqRel);
        assert_eq!(padded.load(Ordering::Acquire), 42);
        assert_eq!(padded.into_inner().into_inner(), 42);
    }

    #[test]
    fn hardware_profile_detects_cores_and_computes_bounded_tuning_plans() {
        let profile = HardwareProfile::detect();
        assert!(profile.logical_cores >= 1);
        assert!(profile.pointer_width_bits >= 32);
        assert_eq!(profile.cache_line_bytes, CACHE_LINE_BYTES);

        let web_plan = profile.recommend_tuning(WorkloadKind::MixedWebSql);
        assert!(web_plan.sql_pool_max_connections >= web_plan.sql_pool_min_connections);
        assert!(web_plan.tokio_worker_threads >= 1);

        let constrained = HardwareProfile {
            logical_cores: 16,
            total_memory_mib: Some(512),
            is_windows_nt: true,
            ..profile
        };
        let low_mem_plan = constrained.recommend_tuning(WorkloadKind::MixedWebSql);
        assert_eq!(low_mem_plan.sql_pool_max_connections, 8);
        assert!(low_mem_plan
            .notes
            .iter()
            .any(|n| n.contains("Windows 10/11 IOCP")));
    }
}
