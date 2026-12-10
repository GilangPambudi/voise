use super::VIRTUAL_NODE_NAME;
use super::graph::GraphState;
use super::hotplug::GraphWatcher;
use crate::error::AudioError;
use crossbeam_channel::Sender;
use std::sync::{Arc, Mutex};
use voise_core::EngineEvent;

pub struct SessionWatcher {
    watcher: GraphWatcher,
    virtual_capture_id: Arc<Mutex<Option<String>>>,
}

impl SessionWatcher {
    pub fn start(event_tx: Sender<EngineEvent>) -> Result<Self, AudioError> {
        let virtual_capture_id: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let last_apps: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let watcher = GraphWatcher::spawn("voise-sessions", move || {
            let event_tx = event_tx.clone();
            let last_apps = Arc::clone(&last_apps);
            Box::new(move |state: &GraphState| {
                let apps = state.consumers_of(VIRTUAL_NODE_NAME);
                let Ok(mut last) = last_apps.lock() else {
                    return;
                };
                if *last != apps {
                    last.clone_from(&apps);
                    let _ = event_tx.try_send(EngineEvent::ConnectedAppsChanged(apps));
                }
            })
        })?;
        Ok(Self {
            watcher,
            virtual_capture_id,
        })
    }

    pub fn set_virtual_capture_id(&self, id: Option<String>) {
        if let Ok(mut guard) = self.virtual_capture_id.lock() {
            *guard = id;
        }
    }

    pub fn id_handle(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.virtual_capture_id)
    }

    pub fn stop(self) {
        drop(self.watcher);
    }
}
