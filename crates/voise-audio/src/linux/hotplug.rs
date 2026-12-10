use super::graph::{ChangeHandler, GraphState, attach_graph};
use super::stream::PwContext;
use crate::error::AudioError;
use pipewire as pw;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const RECONNECT_DELAY: Duration = Duration::from_secs(2);
const STOP_POLL: Duration = Duration::from_millis(250);

pub struct GraphWatcher {
    stop: Arc<AtomicBool>,
    quit_tx: Arc<Mutex<Option<pw::channel::Sender<()>>>>,
    handle: Option<JoinHandle<()>>,
}

impl GraphWatcher {
    pub fn spawn<F>(name: &str, make_handler: F) -> Result<Self, AudioError>
    where
        F: Fn() -> Box<dyn Fn(&GraphState)> + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let quit_tx: Arc<Mutex<Option<pw::channel::Sender<()>>>> = Arc::new(Mutex::new(None));
        let stop_flag = Arc::clone(&stop);
        let quit_slot = Arc::clone(&quit_tx);

        let handle = thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                while !stop_flag.load(Ordering::Acquire) {
                    if let Ok(ctx) = PwContext::connect() {
                        let (tx, rx) = pw::channel::channel::<()>();
                        if let Ok(mut slot) = quit_slot.lock() {
                            *slot = Some(tx);
                        }
                        if stop_flag.load(Ordering::Acquire) {
                            break;
                        }
                        let _quit = rx.attach(ctx.mainloop.loop_(), {
                            let mainloop = ctx.mainloop.clone();
                            move |()| mainloop.quit()
                        });
                        let inner = make_handler();
                        let handler: ChangeHandler = Rc::new(move |state| inner(state));
                        if let Ok(session) = attach_graph(&ctx.mainloop, &ctx.core, handler, false)
                        {
                            ctx.mainloop.run();
                            drop(session);
                        }
                        if let Ok(mut slot) = quit_slot.lock() {
                            *slot = None;
                        }
                    }
                    let mut waited = Duration::ZERO;
                    while waited < RECONNECT_DELAY && !stop_flag.load(Ordering::Acquire) {
                        thread::sleep(STOP_POLL);
                        waited += STOP_POLL;
                    }
                }
            })?;

        Ok(Self {
            stop,
            quit_tx,
            handle: Some(handle),
        })
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(slot) = self.quit_tx.lock()
            && let Some(tx) = slot.as_ref()
        {
            let _ = tx.send(());
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for GraphWatcher {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub struct HotplugWatcher {
    watcher: GraphWatcher,
}

impl HotplugWatcher {
    pub fn start(notify_tx: crossbeam_channel::Sender<()>) -> Result<Self, AudioError> {
        let last: Arc<Mutex<Option<Vec<String>>>> = Arc::new(Mutex::new(None));
        let watcher = GraphWatcher::spawn("voise-hotplug", move || {
            let notify_tx = notify_tx.clone();
            let last = Arc::clone(&last);
            Box::new(move |state: &GraphState| {
                let sig = state.device_signature();
                let Ok(mut last) = last.lock() else {
                    return;
                };
                if last.as_ref().is_some_and(|prev| *prev != sig) {
                    let _ = notify_tx.try_send(());
                }
                *last = Some(sig);
            })
        })?;
        Ok(Self { watcher })
    }

    pub fn stop(mut self) {
        self.watcher.shutdown();
    }
}
