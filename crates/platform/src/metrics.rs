//! CPU, memory and GPU usage of one process.

use crate::wide;
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

pub struct ProcessMetrics {
    last_cpu: u64,
    last_time: Instant,
    cores: f32,
    gpu: Option<GpuCounter>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    /// Share of the whole machine, 0–100.
    pub cpu_percent: f32,
    /// Private memory, in MB.
    pub ram_mb: f32,
    /// Busiest GPU engine used by this process, 0–100, the way Task Manager reports it.
    pub gpu_percent: Option<f32>,
}

impl ProcessMetrics {
    pub fn for_self(with_gpu: bool) -> Self {
        Self {
            last_cpu: cpu_time(),
            last_time: Instant::now(),
            cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32,
            gpu: with_gpu.then(|| GpuCounter::open(std::process::id())).flatten(),
        }
    }

    /// Usage since the previous call. Call about once a second.
    pub fn sample(&mut self) -> Sample {
        let (cpu, now) = (cpu_time(), Instant::now());
        let wall = now.duration_since(self.last_time).as_secs_f32().max(1e-3);
        let busy = cpu.saturating_sub(self.last_cpu) as f32 / 1e7;
        (self.last_cpu, self.last_time) = (cpu, now);
        Sample {
            cpu_percent: busy / wall / self.cores * 100.0,
            ram_mb: private_bytes() as f32 / 1_048_576.0,
            gpu_percent: self.gpu.as_mut().and_then(GpuCounter::read),
        }
    }
}

/// Kernel plus user time in 100 ns units.
fn cpu_time() -> u64 {
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the pseudo-handle is always valid; all four are writable out-parameters.
    let ok = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user)
    };
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    if ok.is_ok() { ticks(kernel) + ticks(user) } else { 0 }
}

fn private_bytes() -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: `size` matches the extended structure we pass.
    let ok = unsafe {
        GetProcessMemoryInfo(GetCurrentProcess(), &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size)
    };
    if ok.is_ok() { counters.PrivateUsage } else { 0 }
}

struct GpuCounter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl GpuCounter {
    fn open(pid: u32) -> Option<Self> {
        let path = wide(format!(r"\GPU Engine(pid_{pid}_*)\Utilization Percentage"));
        let (mut query, mut counter) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        // SAFETY: valid out-parameters; the query is closed here on failure and in Drop otherwise.
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
        }
        Some(Self { query, counter })
    }

    fn read(&mut self) -> Option<f32> {
        // SAFETY: standard two-call pattern; the buffer is u64-aligned and as large as PDH asked for.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut bytes, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
            if bytes == 0 {
                return Some(0.0);
            }
            let mut buffer = vec![0u64; bytes as usize / 8 + 1];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items)) != 0 {
                return None;
            }
            let values = std::slice::from_raw_parts(items, count as usize);
            let busiest = values
                .iter()
                .filter(|v| v.FmtValue.CStatus == 0)
                .map(|v| v.FmtValue.Anonymous.doubleValue)
                .fold(0.0, f64::max);
            Some(busiest as f32)
        }
    }
}

impl Drop for GpuCounter {
    fn drop(&mut self) {
        // SAFETY: we own the query and close it once.
        unsafe { PdhCloseQuery(self.query) };
    }
}

// SAFETY: PDH handles are not tied to a thread, and `&mut self` prevents concurrent use.
unsafe impl Send for GpuCounter {}
