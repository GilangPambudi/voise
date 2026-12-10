use crate::error::AudioError;
use pipewire as pw;
use pw::types::ObjectType;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;
use voise_core::{
    AudioDeviceInfo, DeviceInventory, DeviceKind, VOISE_VIRTUAL_OUTPUT_ID,
    VOISE_VIRTUAL_OUTPUT_NAME,
};

const COLLECT_TIMEOUT: Duration = Duration::from_millis(2500);
const DEFAULT_SINK_KEY: &str = "default.audio.sink";
const DEFAULT_SOURCE_KEY: &str = "default.audio.source";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeEntry {
    pub name: String,
    pub description: String,
    pub class: String,
    pub app: Option<String>,
}

impl NodeEntry {
    pub fn is_source(&self) -> bool {
        self.class.starts_with("Audio/Source")
    }

    pub fn is_sink(&self) -> bool {
        self.class.starts_with("Audio/Sink")
    }

    pub fn is_device(&self) -> bool {
        self.is_source() || self.is_sink()
    }

    pub fn display_name(&self) -> &str {
        if self.description.is_empty() {
            &self.name
        } else {
            &self.description
        }
    }

    pub fn consumer_label(&self) -> &str {
        self.app.as_deref().unwrap_or_else(|| self.display_name())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphState {
    pub nodes: BTreeMap<u32, NodeEntry>,
    pub links: BTreeMap<u32, (u32, u32)>,
    pub default_sink: Option<String>,
    pub default_source: Option<String>,
}

impl GraphState {
    pub fn to_inventory(&self) -> DeviceInventory {
        let mut capture = Vec::new();
        let mut render = vec![AudioDeviceInfo {
            id: VOISE_VIRTUAL_OUTPUT_ID.to_string(),
            name: VOISE_VIRTUAL_OUTPUT_NAME.to_string(),
            kind: DeviceKind::Render,
            sample_rate: super::INTERNAL_RATE,
            channels: 1,
            is_default: false,
        }];
        for node in self.nodes.values() {
            if node.is_source() {
                capture.push(AudioDeviceInfo {
                    id: node.name.clone(),
                    name: node.display_name().to_string(),
                    kind: DeviceKind::Capture,
                    sample_rate: super::INTERNAL_RATE,
                    channels: 1,
                    is_default: self.default_source.as_deref() == Some(node.name.as_str()),
                });
            } else if node.is_sink() {
                render.push(AudioDeviceInfo {
                    id: node.name.clone(),
                    name: node.display_name().to_string(),
                    kind: DeviceKind::Render,
                    sample_rate: super::INTERNAL_RATE,
                    channels: 2,
                    is_default: self.default_sink.as_deref() == Some(node.name.as_str()),
                });
            }
        }
        DeviceInventory { capture, render }
    }

    pub fn device_signature(&self) -> Vec<String> {
        let mut sig: Vec<String> = self
            .nodes
            .values()
            .filter(|n| n.is_device() && n.name != super::VIRTUAL_NODE_NAME)
            .map(|n| format!("{}|{}|{}", n.class, n.name, n.description))
            .collect();
        sig.sort();
        sig.push(format!("sink={:?}", self.default_sink));
        sig.push(format!("source={:?}", self.default_source));
        sig
    }

    pub fn consumers_of(&self, node_name: &str) -> Vec<String> {
        let Some(source_id) = self
            .nodes
            .iter()
            .find(|(_, n)| n.name == node_name)
            .map(|(id, _)| *id)
        else {
            return Vec::new();
        };
        let mut apps: Vec<String> = self
            .links
            .values()
            .filter(|(out_node, _)| *out_node == source_id)
            .filter_map(|(_, in_node)| self.nodes.get(in_node))
            .map(|n| n.consumer_label().to_string())
            .collect();
        apps.sort();
        apps.dedup();
        apps
    }
}

pub fn parse_default_name(value: &str) -> Option<String> {
    let key = "\"name\"";
    let after_key = &value[value.find(key)? + key.len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
    let body = after_colon.strip_prefix('"')?;
    let end = body.find('"')?;
    let name = &body[..end];
    (!name.is_empty()).then(|| name.to_string())
}

fn node_from_props(props: &pw::spa::utils::dict::DictRef) -> NodeEntry {
    let get = |key: &str| props.get(key).map(str::to_string);
    NodeEntry {
        name: get("node.name").unwrap_or_default(),
        description: get("node.description")
            .or_else(|| get("node.nick"))
            .unwrap_or_default(),
        class: get("media.class").unwrap_or_default(),
        app: get("application.name"),
    }
}

fn link_from_props(props: &pw::spa::utils::dict::DictRef) -> Option<(u32, u32)> {
    let out_node = props.get("link.output.node")?.parse().ok()?;
    let in_node = props.get("link.input.node")?.parse().ok()?;
    Some((out_node, in_node))
}

pub type ChangeHandler = Rc<dyn Fn(&GraphState)>;

pub struct GraphSession {
    _registry_listener: pw::registry::Listener,
    _core_listener: pw::core::Listener,
    _metadata: Rc<RefCell<Vec<(pw::metadata::Metadata, pw::metadata::MetadataListener)>>>,
    _registry: pw::registry::RegistryRc,
    pub state: Rc<RefCell<GraphState>>,
}

pub fn attach_graph(
    mainloop: &pw::main_loop::MainLoopRc,
    core: &pw::core::CoreRc,
    on_ready_change: ChangeHandler,
    quit_on_ready: bool,
) -> Result<GraphSession, AudioError> {
    let registry = core
        .get_registry_rc()
        .map_err(|e| AudioError::StreamInit(format!("pipewire registry: {e}")))?;
    let state = Rc::new(RefCell::new(GraphState::default()));
    let ready = Rc::new(Cell::new(false));
    let metadata: Rc<RefCell<Vec<(pw::metadata::Metadata, pw::metadata::MetadataListener)>>> =
        Rc::new(RefCell::new(Vec::new()));

    let notify = {
        let state = Rc::clone(&state);
        let ready = Rc::clone(&ready);
        let handler = Rc::clone(&on_ready_change);
        Rc::new(move || {
            if ready.get() {
                handler(&state.borrow());
            }
        })
    };

    let registry_listener = {
        let registry_weak = registry.downgrade();
        let state_add = Rc::clone(&state);
        let state_remove = Rc::clone(&state);
        let metadata = Rc::clone(&metadata);
        let notify_add = Rc::clone(&notify);
        let notify_remove = Rc::clone(&notify);
        registry
            .add_listener_local()
            .global(move |global| {
                let Some(props) = global.props else {
                    return;
                };
                match global.type_ {
                    ObjectType::Node => {
                        state_add
                            .borrow_mut()
                            .nodes
                            .insert(global.id, node_from_props(props));
                        notify_add();
                    }
                    ObjectType::Link => {
                        if let Some(link) = link_from_props(props) {
                            state_add.borrow_mut().links.insert(global.id, link);
                            notify_add();
                        }
                    }
                    ObjectType::Metadata => {
                        if props.get("metadata.name") != Some("default") {
                            return;
                        }
                        let Some(registry) = registry_weak.upgrade() else {
                            return;
                        };
                        let Ok(meta) = registry.bind::<pw::metadata::Metadata, _>(global) else {
                            return;
                        };
                        let state_meta = Rc::clone(&state_add);
                        let notify_meta = Rc::clone(&notify_add);
                        let listener = meta
                            .add_listener_local()
                            .property(move |subject, key, _type, value| {
                                if subject != pw::core::PW_ID_CORE {
                                    return 0;
                                }
                                let parsed = value.and_then(parse_default_name);
                                let mut st = state_meta.borrow_mut();
                                match key {
                                    Some(DEFAULT_SINK_KEY) => st.default_sink = parsed,
                                    Some(DEFAULT_SOURCE_KEY) => st.default_source = parsed,
                                    None => {
                                        st.default_sink = None;
                                        st.default_source = None;
                                    }
                                    _ => return 0,
                                }
                                drop(st);
                                notify_meta();
                                0
                            })
                            .register();
                        metadata.borrow_mut().push((meta, listener));
                    }
                    _ => {}
                }
            })
            .global_remove(move |id| {
                let mut st = state_remove.borrow_mut();
                let removed = st.nodes.remove(&id).is_some() || st.links.remove(&id).is_some();
                drop(st);
                if removed {
                    notify_remove();
                }
            })
            .register()
    };

    let pending = Rc::new(Cell::new(None));
    let round = Rc::new(Cell::new(0u8));
    let first = core
        .sync(0)
        .map_err(|e| AudioError::StreamInit(format!("pipewire sync: {e}")))?;
    pending.set(Some(first));

    let core_listener = {
        let core_weak = core.downgrade();
        let mainloop_done = mainloop.clone();
        let mainloop_err = mainloop.clone();
        let ready = Rc::clone(&ready);
        let notify = Rc::clone(&notify);
        core.add_listener_local()
            .done(move |id, seq| {
                if id != pw::core::PW_ID_CORE || pending.get() != Some(seq) {
                    return;
                }
                if round.get() == 0 {
                    round.set(1);
                    if let Some(core) = core_weak.upgrade()
                        && let Ok(next) = core.sync(0)
                    {
                        pending.set(Some(next));
                        return;
                    }
                }
                pending.set(None);
                ready.set(true);
                notify();
                if quit_on_ready {
                    mainloop_done.quit();
                }
            })
            .error(move |id, _seq, _res, _message| {
                if id == pw::core::PW_ID_CORE {
                    mainloop_err.quit();
                }
            })
            .register()
    };

    Ok(GraphSession {
        _registry_listener: registry_listener,
        _core_listener: core_listener,
        _metadata: metadata,
        _registry: registry,
        state,
    })
}

pub fn collect_once() -> Result<GraphState, AudioError> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)
        .map_err(|e| AudioError::StreamInit(format!("pipewire main loop: {e}")))?;
    let context = pw::context::ContextRc::new(&mainloop, None)
        .map_err(|e| AudioError::StreamInit(format!("pipewire context: {e}")))?;
    let core = context
        .connect_rc(None)
        .map_err(|e| AudioError::StreamInit(format!("pipewire connect: {e}")))?;

    let completed = Rc::new(Cell::new(false));
    let handler: ChangeHandler = {
        let completed = Rc::clone(&completed);
        Rc::new(move |_| completed.set(true))
    };
    let session = attach_graph(&mainloop, &core, handler, true)?;

    let timer = mainloop.loop_().add_timer({
        let mainloop = mainloop.clone();
        move |_| mainloop.quit()
    });
    let _ = timer.update_timer(Some(COLLECT_TIMEOUT), None);

    mainloop.run();

    if !completed.get() {
        return Err(AudioError::StreamInit(
            "PipeWire did not answer in time".to_string(),
        ));
    }
    let state = session.state.borrow().clone();
    drop(timer);
    drop(session);
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, desc: &str, class: &str, app: Option<&str>) -> NodeEntry {
        NodeEntry {
            name: name.into(),
            description: desc.into(),
            class: class.into(),
            app: app.map(str::to_string),
        }
    }

    #[test]
    fn parses_default_metadata_json() {
        assert_eq!(
            parse_default_name(r#"{ "name": "alsa_input.usb-KiiP_M9-00.mono-fallback" }"#),
            Some("alsa_input.usb-KiiP_M9-00.mono-fallback".to_string())
        );
        assert_eq!(
            parse_default_name(r#"{"name":"bluez_output.AA"}"#),
            Some("bluez_output.AA".to_string())
        );
        assert_eq!(parse_default_name(r#"{"name":""}"#), None);
        assert_eq!(parse_default_name("garbage"), None);
    }

    #[test]
    fn inventory_lists_devices_and_builtin_virtual_output() {
        let mut state = GraphState::default();
        state.nodes.insert(
            40,
            node("alsa_input.kiip", "KiiP M9 Mono", "Audio/Source", None),
        );
        state
            .nodes
            .insert(41, node("alsa_output.hp", "Headphones", "Audio/Sink", None));
        state.nodes.insert(
            42,
            node(
                "voise_microphone",
                "Voise Microphone",
                "Audio/Source",
                Some("Voise"),
            ),
        );
        state.nodes.insert(
            43,
            node("Discord", "", "Stream/Input/Audio", Some("Discord")),
        );
        state.default_source = Some("alsa_input.kiip".into());
        state.default_sink = Some("alsa_output.hp".into());

        let inv = state.to_inventory();
        assert_eq!(inv.capture.len(), 2);
        assert!(
            inv.find_capture("alsa_input.kiip")
                .is_some_and(|d| d.is_default)
        );
        assert_eq!(
            inv.resolve_capture(None).map(|d| d.id.as_str()),
            Some("alsa_input.kiip")
        );
        assert_eq!(
            inv.resolve_virtual_sink(None, false).map(|d| d.id.as_str()),
            Some(VOISE_VIRTUAL_OUTPUT_ID)
        );
        assert_eq!(
            inv.resolve_monitor(None).map(|d| d.id.as_str()),
            Some("alsa_output.hp")
        );
        assert!(inv.is_loopback_conflict("voise_microphone", VOISE_VIRTUAL_OUTPUT_ID));
        assert!(!inv.is_loopback_conflict("alsa_input.kiip", VOISE_VIRTUAL_OUTPUT_ID));
        assert_eq!(
            inv.find_virtual_loopback_capture().map(|d| d.id.as_str()),
            Some("voise_microphone")
        );
    }

    #[test]
    fn consumers_follow_links_from_the_virtual_mic() {
        let mut state = GraphState::default();
        state.nodes.insert(
            42,
            node("voise_microphone", "Voise Microphone", "Audio/Source", None),
        );
        state.nodes.insert(
            50,
            node(
                "WEBRTC VoiceEngine",
                "",
                "Stream/Input/Audio",
                Some("Discord"),
            ),
        );
        state.nodes.insert(
            51,
            node("obs-capture", "OBS mic", "Stream/Input/Audio", None),
        );
        state.links.insert(60, (42, 50));
        state.links.insert(61, (42, 50));
        state.links.insert(62, (42, 51));
        state.links.insert(63, (7, 51));
        assert_eq!(
            state.consumers_of("voise_microphone"),
            vec!["Discord".to_string(), "OBS mic".to_string()]
        );
        assert!(state.consumers_of("missing").is_empty());
    }

    #[test]
    fn signature_ignores_own_virtual_node_and_streams() {
        let mut a = GraphState::default();
        a.nodes
            .insert(1, node("alsa_input.kiip", "KiiP", "Audio/Source", None));
        let mut b = a.clone();
        b.nodes.insert(
            2,
            node("voise_microphone", "Voise Microphone", "Audio/Source", None),
        );
        b.nodes
            .insert(3, node("Discord", "", "Stream/Input/Audio", None));
        assert_eq!(a.device_signature(), b.device_signature());
        b.default_source = Some("alsa_input.kiip".into());
        assert_ne!(a.device_signature(), b.device_signature());
    }
}
