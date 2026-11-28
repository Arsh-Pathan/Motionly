use crossbeam_channel::{Receiver, Sender, unbounded};
use motionly_core::{HotkeyConfig, KeyCombo};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    StartStop,
    PauseResume,
    AddZoomMarker,
}

pub struct HotkeyListener {
    config: Arc<Mutex<HotkeyConfig>>,
    stop: Arc<AtomicBool>,
    rx: Receiver<HotkeyEvent>,
    join: Option<JoinHandle<()>>,
}

impl HotkeyListener {
    pub fn start(initial: HotkeyConfig) -> Self {
        let config = Arc::new(Mutex::new(initial));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx): (Sender<HotkeyEvent>, Receiver<HotkeyEvent>) = unbounded();

        let cfg_c = config.clone();
        let stop_c = stop.clone();

        let join = std::thread::Builder::new()
            .name("motionly-hotkeys".into())
            .spawn(move || {
                let mut prev = [false; 3];
                while !stop_c.load(Ordering::Relaxed) {
                    let cfg = cfg_c.lock().clone();
                    let cur = [
                        is_combo_pressed(&cfg.start_stop),
                        is_combo_pressed(&cfg.pause_resume),
                        is_combo_pressed(&cfg.add_zoom_marker),
                    ];
                    if cur[0] && !prev[0] {
                        let _ = tx.send(HotkeyEvent::StartStop);
                    }
                    if cur[1] && !prev[1] {
                        let _ = tx.send(HotkeyEvent::PauseResume);
                    }
                    if cur[2] && !prev[2] {
                        let _ = tx.send(HotkeyEvent::AddZoomMarker);
                    }
                    prev = cur;
                    std::thread::sleep(Duration::from_millis(25));
                }
            })
            .ok();

        Self {
            config,
            stop,
            rx,
            join,
        }
    }

    pub fn update_config(&self, cfg: HotkeyConfig) {
        *self.config.lock() = cfg;
    }

    pub fn try_recv(&self) -> Option<HotkeyEvent> {
        self.rx.try_recv().ok()
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn is_key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

fn is_combo_pressed(combo: &KeyCombo) -> bool {
    if combo.vk_code == 0 {
        return false;
    }
    let ctrl = is_key_down(VK_CONTROL.0);
    let shift = is_key_down(VK_SHIFT.0);
    let alt = is_key_down(VK_MENU.0);
    ctrl == combo.ctrl
        && shift == combo.shift
        && alt == combo.alt
        && is_key_down(combo.vk_code)
}
