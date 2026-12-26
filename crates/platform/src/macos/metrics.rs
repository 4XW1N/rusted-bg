//! Processor and memory use of this process and the ones it started (the video decoder).

use std::ffi::{c_int, c_void};
use std::time::Instant;

/// `rusage_info_v0` from `sys/resource.h`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Usage {
    uuid: [u8; 16],
    user_time: u64,
    system_time: u64,
    package_idle_wakeups: u64,
    interrupt_wakeups: u64,
    pageins: u64,
    wired_size: u64,
    resident_size: u64,
    phys_footprint: u64,
    start_time: u64,
    exit_time: u64,
}

#[repr(C)]
#[derive(Default)]
struct Timebase {
    numer: u32,
    denom: u32,
}

unsafe extern "C" {
    fn proc_pid_rusage(pid: c_int, flavor: c_int, buffer: *mut c_void) -> c_int;
    fn proc_listchildpids(parent: c_int, buffer: *mut c_void, size: c_int) -> c_int;
    fn mach_timebase_info(info: *mut Timebase) -> c_int;
}

pub struct ProcessMetrics {
    cores: f64,
    /// Nanoseconds per unit of the times above. Not 1 on Apple processors.
    unit: f64,
    last: Option<(Instant, f64)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    /// Share of the whole computer, over all cores.
    pub cpu_percent: f32,
    pub ram_mb: f32,
    pub gpu_percent: Option<f32>,
}

fn usage(pid: i32) -> Option<Usage> {
    let mut usage = Usage::default();
    // SAFETY: flavor 0 fills exactly the structure above.
    (unsafe { proc_pid_rusage(pid, 0, (&raw mut usage).cast()) } == 0).then_some(usage)
}

fn children(pid: i32) -> Vec<i32> {
    let mut found = [0i32; 64];
    // SAFETY: the size is the one of the buffer.
    let count = unsafe { proc_listchildpids(pid, found.as_mut_ptr().cast(), size_of_val(&found) as c_int) };
    found.into_iter().take(count.max(0) as usize).filter(|p| *p > 0).collect()
}

impl ProcessMetrics {
    pub fn for_self(_with_gpu: bool) -> Self {
        let mut base = Timebase::default();
        // SAFETY: fills the structure it is given.
        let known = unsafe { mach_timebase_info(&mut base) } == 0 && base.denom != 0;
        let unit = if known { base.numer as f64 / base.denom as f64 } else { 1.0 };
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut metrics = Self { cores, unit, last: None };
        metrics.sample();
        metrics
    }

    pub fn sample(&mut self) -> Sample {
        let own = std::process::id() as i32;
        let (mut time, mut memory) = (0.0, 0u64);
        for pid in std::iter::once(own).chain(children(own)) {
            if let Some(usage) = usage(pid) {
                time += (usage.user_time + usage.system_time) as f64 * self.unit / 1e9;
                memory += usage.phys_footprint;
            }
        }
        let now = Instant::now();
        let cpu = match self.last {
            // A decoder that ended takes its time with it, which must not show as a negative load.
            Some((then, before)) if now > then => (time - before).max(0.0) / (now - then).as_secs_f64() / self.cores,
            _ => 0.0,
        };
        self.last = Some((now, time));
        Sample { cpu_percent: (cpu * 100.0) as f32, ram_mb: (memory as f64 / 1_048_576.0) as f32, gpu_percent: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_busy_thread_is_measured() {
        let mut metrics = ProcessMetrics::for_self(false);
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(400) {
            std::hint::spin_loop();
        }
        let sample = metrics.sample();
        assert!(sample.cpu_percent > 0.5 && sample.cpu_percent <= 105.0, "{sample:?}");
        assert!(sample.ram_mb > 0.05, "{sample:?}");
    }
}
