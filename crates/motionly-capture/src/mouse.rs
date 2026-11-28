use motionly_core::{CaptureSourceKind, MouseButton, MouseClickEvent, MouseSample, MouseTrack};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};

pub struct MouseTracker {
    stop_flag: Arc<AtomicBool>,
    _paused_flag: Arc<AtomicBool>,
    track: Arc<Mutex<MouseTrack>>,
    join: Option<JoinHandle<()>>,
}

impl MouseTracker {
    pub fn start(
        source: CaptureSourceKind,
        start_time: Instant,
        paused_flag: Arc<AtomicBool>,
    ) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let track = Arc::new(Mutex::new(MouseTrack::default()));

        let stop_c = stop_flag.clone();
        let pause_c = paused_flag.clone();
        let track_c = track.clone();

        let join = std::thread::Builder::new()
            .name("motionly-mouse-tracker".into())
            .spawn(move || {
                let mut prev_l = false;
                let mut prev_r = false;
                let mut paused_accum = Duration::ZERO;
                let mut pause_started: Option<Instant> = None;

                while !stop_c.load(Ordering::Relaxed) {
                    let is_paused = pause_c.load(Ordering::Relaxed);
                    if is_paused {
                        if pause_started.is_none() {
                            pause_started = Some(Instant::now());
                        }
                        std::thread::sleep(Duration::from_millis(16));
                        continue;
                    } else if let Some(ps) = pause_started.take() {
                        paused_accum += ps.elapsed();
                    }

                    let t = start_time
                        .elapsed()
                        .saturating_sub(paused_accum)
                        .as_secs_f64();

                    let mut pt = POINT::default();
                    let ok = unsafe { GetCursorPos(&mut pt) }.is_ok();
                    if ok {
                        let (nx, ny) = normalize_cursor(&source, pt);
                        let l_down = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                        let r_down = unsafe { (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0 };

                        let mut guard = track_c.lock();
                        guard.samples.push(MouseSample {
                            time_sec: t,
                            x: nx,
                            y: ny,
                            left_down: l_down,
                            right_down: r_down,
                        });

                        if l_down && !prev_l {
                            guard.clicks.push(MouseClickEvent {
                                time_sec: t,
                                x: nx,
                                y: ny,
                                button: MouseButton::Left,
                            });
                        }
                        if r_down && !prev_r {
                            guard.clicks.push(MouseClickEvent {
                                time_sec: t,
                                x: nx,
                                y: ny,
                                button: MouseButton::Right,
                            });
                        }

                        prev_l = l_down;
                        prev_r = r_down;
                    }

                    // ~120 Hz sampling
                    std::thread::sleep(Duration::from_millis(8));
                }
            })
            .ok();

        Self {
            stop_flag,
            _paused_flag: paused_flag,
            track,
            join,
        }
    }

    pub fn stop(mut self) -> MouseTrack {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        self.track.lock().clone()
    }
}

fn normalize_cursor(source: &CaptureSourceKind, pt: POINT) -> (f32, f32) {
    match source {
        CaptureSourceKind::Monitor {
            left,
            top,
            width,
            height,
            ..
        } => {
            let w = (*width).max(1) as f32;
            let h = (*height).max(1) as f32;
            let nx = ((pt.x - *left) as f32 / w).clamp(0.0, 1.0);
            let ny = ((pt.y - *top) as f32 / h).clamp(0.0, 1.0);
            (nx, ny)
        }
        CaptureSourceKind::Window { hwnd, .. } => {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(HWND(*hwnd as *mut _), &mut rect) }.is_ok() {
                let w = (rect.right - rect.left).max(1) as f32;
                let h = (rect.bottom - rect.top).max(1) as f32;
                let nx = ((pt.x - rect.left) as f32 / w).clamp(0.0, 1.0);
                let ny = ((pt.y - rect.top) as f32 / h).clamp(0.0, 1.0);
                (nx, ny)
            } else {
                (0.5, 0.5)
            }
        }
    }
}
