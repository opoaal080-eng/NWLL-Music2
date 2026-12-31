//! Only an atomic onset flag crosses from the render callback to the lamp.
//! The low bit holds a pending hit. The remaining bits identify the item,
//! so a retiring crossfade tail cannot light the next song.
use crate::beat::{Gate, Onset, PULSE_MS};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering::*},
    OnceLock,
};
use std::thread;
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(2);
static ACTIVE: AtomicU64 = AtomicU64::new(0);
static VISIBLE: AtomicBool = AtomicBool::new(true);
static WORKER: OnceLock<Option<thread::Thread>> = OnceLock::new();
static UNAVAILABLE: AtomicBool = AtomicBool::new(false);
extern "C" {
    fn nw_torch(on: i32) -> i32;
}

pub(super) fn token(enabled: bool) -> u64 {
    if enabled {
        NEXT.fetch_add(2, Relaxed)
    } else {
        0
    }
}
pub(crate) fn visible(on: bool) {
    VISIBLE.store(on, Release);
    if !on {
        set(0);
    }
}
pub(crate) fn unavailable() -> bool {
    UNAVAILABLE.swap(false, AcqRel)
}
pub(crate) fn set(id: u64) {
    let id = if VISIBLE.load(Acquire) { id } else { 0 };
    if ACTIVE.load(Acquire) & !1 == id {
        return;
    }
    ACTIVE.store(id, Release);
    if id == 0 {
        return;
    }
    let worker = WORKER.get_or_init(|| {
        thread::Builder::new()
            .name("Nightwell lamp".into())
            .spawn(run)
            .ok()
            .map(|t| t.thread().clone())
    });
    if let Some(worker) = worker {
        worker.unpark()
    } else {
        UNAVAILABLE.store(true, Release)
    }
}
fn run() {
    let mut gate = Gate::default();
    let mut failed = 0;
    loop {
        let state = ACTIVE.fetch_and(!1, AcqRel);
        let id = state & !1;
        if id == 0 {
            thread::park();
            continue;
        }
        if state & 1 != 0
            && failed != id
            && gate.allow(Instant::now())
            && ACTIVE.load(Acquire) & !1 == id
        {
            if unsafe { nw_torch(1) } != 0 {
                thread::sleep(Duration::from_millis(PULSE_MS));
                for _ in 0..3 {
                    if unsafe { nw_torch(0) } != 0 {
                        break;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
            } else {
                failed = id;
                UNAVAILABLE.store(true, Release);
            }
        }
        thread::sleep(Duration::from_millis(16));
    }
}

struct Meter {
    id: u64,
    onset: Onset,
    pole: f32,
    low: f32,
    window: usize,
    n: usize,
    sum: f32,
}
#[no_mangle]
extern "C" fn nw_meter_create(rate: f64, id: u64) -> *mut Meter {
    if id == 0 || !(8000.0..=192000.0).contains(&rate) {
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(Meter {
        id,
        onset: Onset::default(),
        pole: (1. - (-std::f64::consts::TAU * 180. / rate).exp()) as f32,
        low: 0.,
        window: (rate * 0.02).round() as usize,
        n: 0,
        sum: 0.,
    }))
}
#[no_mangle]
unsafe extern "C" fn nw_meter_drop(m: *mut Meter) {
    if !m.is_null() {
        drop(Box::from_raw(m))
    }
}
// The tap supplies its first checked PCM buffer, including interleaved audio.
#[no_mangle]
unsafe extern "C" fn nw_meter_render(
    m: *mut Meter,
    data: *const std::ffi::c_void,
    frames: u32,
    channels: u32,
    bits: u32,
) {
    let Some(m) = m.as_mut() else { return };
    if ACTIVE.load(Relaxed) != m.id
        || data.is_null()
        || !(1..=65536).contains(&frames)
        || !(1..=8).contains(&channels)
    {
        return;
    }
    for i in (0..frames as usize * channels as usize).step_by(channels as usize) {
        let x = match bits {
            32 => data.cast::<f32>().add(i).read_unaligned(),
            16 => data.cast::<i16>().add(i).read_unaligned() as f32 / 32768.,
            _ => return,
        };
        let x = if x.is_finite() { x.clamp(-1., 1.) } else { 0. };
        m.low += m.pole * (x - m.low);
        m.sum += m.low * m.low + 0.12 * x * x;
        m.n += 1;
        if m.n == m.window {
            if m.onset.hit(m.sum / m.n as f32, 0.02) {
                let _ = ACTIVE.compare_exchange(m.id, m.id | 1, Relaxed, Relaxed);
            }
            m.n = 0;
            m.sum = 0.;
        }
    }
}
