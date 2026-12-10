use crate::error::AudioError;
use pipewire as pw;
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::thread::{self, JoinHandle};

pub struct PwContext {
    pub mainloop: pw::main_loop::MainLoopRc,
    pub core: pw::core::CoreRc,
    pub stopping: Rc<Cell<bool>>,
    _context: pw::context::ContextRc,
}

impl PwContext {
    pub fn fail_once(&self, notify: impl Fn() + 'static) -> impl Fn() + 'static {
        let stopping = Rc::clone(&self.stopping);
        let mainloop = self.mainloop.clone();
        move || {
            if !stopping.replace(true) {
                notify();
                mainloop.quit();
            }
        }
    }
}

impl PwContext {
    pub fn connect() -> Result<Self, AudioError> {
        pw::init();
        let mainloop = pw::main_loop::MainLoopRc::new(None)
            .map_err(|e| AudioError::StreamInit(format!("pipewire main loop: {e}")))?;
        let context = pw::context::ContextRc::new(&mainloop, None)
            .map_err(|e| AudioError::StreamInit(format!("pipewire context: {e}")))?;
        let core = context
            .connect_rc(None)
            .map_err(|e| AudioError::StreamInit(format!("pipewire connect: {e}")))?;
        Ok(Self {
            mainloop,
            core,
            stopping: Rc::new(Cell::new(false)),
            _context: context,
        })
    }
}

pub fn watch_core_errors(ctx: &PwContext, fail: Rc<impl Fn() + 'static>) -> pw::core::Listener {
    ctx.core
        .add_listener_local()
        .error(move |id, _seq, _res, _message| {
            if id == pw::core::PW_ID_CORE {
                fail();
            }
        })
        .register()
}

pub struct StreamThread {
    quit_tx: pw::channel::Sender<()>,
    handle: Option<JoinHandle<()>>,
}

impl StreamThread {
    pub fn spawn<F>(name: &str, setup: F) -> Result<(Self, u32, u16), AudioError>
    where
        F: FnOnce(&PwContext) -> Result<(Box<dyn Any>, u32, u16), AudioError> + Send + 'static,
    {
        let (quit_tx, quit_rx) = pw::channel::channel::<()>();
        let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<(u32, u16), AudioError>>(1);

        let handle = thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                let ctx = match PwContext::connect() {
                    Ok(ctx) => ctx,
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };
                let (keep, rate, channels) = match setup(&ctx) {
                    Ok(parts) => parts,
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };
                let _quit = quit_rx.attach(ctx.mainloop.loop_(), {
                    let mainloop = ctx.mainloop.clone();
                    let stopping = Rc::clone(&ctx.stopping);
                    move |()| {
                        stopping.set(true);
                        mainloop.quit();
                    }
                });
                let _ = init_tx.send(Ok((rate, channels)));
                ctx.mainloop.run();
                drop(keep);
            })?;

        match init_rx.recv_timeout(super::STREAM_INIT_TIMEOUT) {
            Ok(Ok((rate, channels))) => Ok((
                Self {
                    quit_tx,
                    handle: Some(handle),
                },
                rate,
                channels,
            )),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = quit_tx.send(());
                Err(AudioError::StreamInit(
                    "PipeWire stream did not start in time".to_string(),
                ))
            }
        }
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn shutdown(&mut self) {
        let _ = self.quit_tx.send(());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for StreamThread {
    fn drop(&mut self) {
        self.shutdown();
    }
}
