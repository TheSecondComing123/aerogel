//! Isolate timer wake-up behavior from screen generation and VideoToolbox.
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn pacer_qos() -> u32;
    fn pacer_user_initiated() -> i32;
    fn pacer_mach_wait(nanoseconds: u64) -> i32;
}

fn percentile(values: &mut [f64], quantile: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    values[(values.len() as f64 * quantile).ceil() as usize - 1]
}

fn run(fps: u32, mode: &str, elevated: bool) {
    let qos_before = unsafe { pacer_qos() };
    let set_result = if elevated { unsafe { pacer_user_initiated() } } else { 0 };
    let qos_after = unsafe { pacer_qos() };
    let period = Duration::from_secs_f64(1.0 / fps as f64);
    let (_keep_alive, rx) = channel::<()>();
    let mut actual = Vec::new();
    for _ in 0..36 {
        let start = Instant::now();
        match mode {
            "recv_timeout" => assert_eq!(rx.recv_timeout(period), Err(RecvTimeoutError::Timeout)),
            "thread_sleep" => std::thread::sleep(period),
            "mach_wait" => assert_eq!(unsafe { pacer_mach_wait(period.as_nanos() as u64) }, 0),
            _ => unreachable!(),
        }
        actual.push(start.elapsed().as_secs_f64() * 1000.);
    }
    let average_fps = 1000. * actual.len() as f64 / actual.iter().sum::<f64>();
    let median = percentile(&mut actual, 0.5);
    let p95 = percentile(&mut actual, 0.95);
    let requested = period.as_secs_f64() * 1000.;
    println!("{{\"fps_requested\":{fps},\"mode\":\"{mode}\",\"elevated\":{elevated},\"qos_before\":{qos_before},\"qos_after\":{qos_after},\"set_result\":{set_result},\"requested_ms\":{requested:.3},\"median_actual_ms\":{median:.3},\"p95_actual_ms\":{p95:.3},\"effective_fps\":{average_fps:.2}}}");
}

fn main() {
    // New thread per test avoids inheriting a previous elevated class. Alternate order.
    for fps in [15, 60] {
        for mode in ["recv_timeout", "thread_sleep", "mach_wait"] {
            for elevated in [false, true] {
                std::thread::spawn(move || run(fps, mode, elevated)).join().unwrap();
            }
        }
    }
}
