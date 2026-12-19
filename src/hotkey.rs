// One unprivileged thread owns the registration and waits for a shortcut or stop event.
// No registration at startup. The registration ends with this process.
use quickfind::R;
use std::sync::Mutex;
use tauri::WebviewWindow;
#[derive(Default)]
pub struct Keys(Mutex<Option<Binding>>);
#[cfg(windows)]
mod native {
    use super::*;
    use std::{
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        ptr::{null, null_mut},
        sync::{mpsc::sync_channel, Arc},
        thread::JoinHandle,
    };
    use windows_sys::Win32::{
        Foundation::WAIT_OBJECT_0,
        System::Threading::{CreateEventW, SetEvent, INFINITE},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    };
    const ID: i32 = 0x2651;
    pub struct Binding {
        stop: Arc<OwnedHandle>,
        worker: Option<JoinHandle<()>>,
    }
    impl Binding {
        pub fn new(win: WebviewWindow) -> R<Self> {
            // SAFETY: unnamed, manual-reset event. The worker and any pending
            // UI callbacks share ownership so a stale wake cannot affect a new binding.
            let event = unsafe { CreateEventW(null(), 1, 0, null()) };
            if event.is_null() {
                return Err("error");
            }
            let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(event) });
            let signal = stop.clone();
            let (started, ready) = sync_channel(1);
            let worker = std::thread::Builder::new()
                .name("quickfind-key".into())
                .spawn(move || {
                    // SAFETY: registration and unregistration run on this same thread.
                    // No window or thread ID is used to signal cancellation.
                    unsafe {
                        let mut msg = MSG::default();
                        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                        if RegisterHotKey(
                            null_mut(),
                            ID,
                            MOD_ALT | MOD_CONTROL | MOD_NOREPEAT,
                            u32::from(VK_SPACE),
                        ) == 0
                        {
                            let _ = started.send(Err("conflict"));
                            return;
                        }
                        let handle = signal.as_raw_handle();
                        if started.send(Ok(())).is_ok() {
                            while MsgWaitForMultipleObjectsEx(
                                1,
                                &handle,
                                INFINITE,
                                QS_HOTKEY,
                                MWMO_INPUTAVAILABLE,
                            ) == WAIT_OBJECT_0 + 1
                            {
                                if PeekMessageW(
                                    &mut msg,
                                    null_mut(),
                                    WM_HOTKEY,
                                    WM_HOTKEY,
                                    PM_REMOVE,
                                ) == 0
                                {
                                    continue;
                                }
                                if msg.message == WM_QUIT {
                                    break;
                                }
                                if msg.message != WM_HOTKEY || msg.wParam != ID as usize {
                                    continue;
                                }
                                let w = win.clone();
                                let pending = Arc::downgrade(&signal);
                                if win
                                    .run_on_main_thread(move || {
                                        if pending.upgrade().is_none() {
                                            return;
                                        }
                                        let _ = w.unminimize();
                                        let _ = w.show();
                                        let _ = w.set_focus();
                                        let _ = w.eval("window.focusQuery?.()");
                                    })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }
                        UnregisterHotKey(null_mut(), ID);
                    }
                })
                .map_err(|_| "error")?;
            ready.recv().map_err(|_| "error")??;
            Ok(Self {
                stop,
                worker: Some(worker),
            })
        }
        pub fn stop(&mut self) -> R<()> {
            // SAFETY: the event remains owned while the worker releases its hotkey.
            if let Some(worker) = self.worker.as_ref() {
                if !worker.is_finished() && unsafe { SetEvent(self.stop.as_raw_handle()) } == 0 {
                    return Err("error");
                }
            }
            if let Some(worker) = self.worker.take() {
                worker.join().map_err(|_| "error")?;
            }
            Ok(())
        }
    }
    impl Drop for Binding {
        fn drop(&mut self) {
            let _ = self.stop();
        }
    }
}
#[cfg(windows)]
use native::Binding;
#[cfg(not(windows))]
struct Binding;
#[tauri::command]
pub fn shortcut(window: WebviewWindow, keys: tauri::State<'_, Keys>, on: bool) -> R<bool> {
    if window.label() != "main" {
        return Err("error");
    }
    #[cfg(windows)]
    {
        let mut hold = keys.0.lock().map_err(|_| "error")?;
        if on && hold.is_none() {
            *hold = Some(Binding::new(window)?);
        }
        if !on {
            if let Some(b) = hold.as_mut() {
                b.stop()?;
            }
            *hold = None;
        }
        Ok(hold.is_some())
    }
    #[cfg(not(windows))]
    {
        let _ = (&keys.0, on);
        Err("error")
    }
}
