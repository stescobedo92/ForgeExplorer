//! Inserted only in a disposable profiling copy. Never linked to a product build.
use stats_alloc::{INSTRUMENTED_SYSTEM, Stats, StatsAlloc};
use std::{alloc::System, sync::OnceLock, time::Instant};
use warpui_core::rendering::{GPUBackend, GPUDeviceType};

#[global_allocator]
static COUNTERS: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;
static CLOCK: OnceLock<Instant> = OnceLock::new();
static DEVICE: OnceLock<(GPUBackend, GPUDeviceType)> = OnceLock::new();

pub struct Phase(&'static str, OnceLock<(u128, Stats)>);

impl Phase {
    pub fn record(&self) {
        self.1.get_or_init(|| {
            let elapsed = CLOCK.get_or_init(Instant::now).elapsed().as_micros();
            (elapsed, COUNTERS.stats())
        });
    }
}

macro_rules! phases {
    ($($key:ident),*) => {
        $(pub static $key: Phase = Phase(stringify!($key), OnceLock::new());)*
        static PHASES: &[&Phase] = &[$(&$key),*];
    }
}
phases!(
    MAIN, BUILDER, CONTEXT, FONT, APPEARANCE, GPU, VIEW, ELEMENTS, DRAWN, CLOSE
);

pub fn selected(info: warpui_core::rendering::GPUDeviceInfo) {
    GPU.record();
    DEVICE.get_or_init(|| (info.backend, info.device_type));
}

/// Flush once on a normal close. No app, device or driver strings are included.
pub fn finish() {
    CLOSE.record();
    if let Some((backend, device)) = DEVICE.get() {
        println!("device {backend:?} {device:?}");
    }
    for phase in PHASES {
        if let Some((us, stats)) = phase.1.get() {
            println!(
                "{} {us} {} {} {} {} {}",
                phase.0,
                stats.allocations,
                stats.reallocations,
                stats.deallocations,
                stats.bytes_allocated,
                stats.bytes_deallocated,
            );
        }
    }
}
