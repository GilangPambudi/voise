use crate::dsp_params::{MixerGains, clamp_finite};
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum VoiceId {
    #[default]
    Clean,
    Deep,
    Chipmunk,
    Robot,
    Alien,
    Radio,
    Telephone,
    Cave,
    Echo,
}

impl VoiceId {
    pub const ALL: [VoiceId; 9] = [
        Self::Clean,
        Self::Deep,
        Self::Chipmunk,
        Self::Robot,
        Self::Alien,
        Self::Radio,
        Self::Telephone,
        Self::Cave,
        Self::Echo,
    ];

    pub fn is_clean(self) -> bool {
        self == Self::Clean
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Clean => "Clean Mic",
            Self::Deep => "Deep",
            Self::Chipmunk => "Chipmunk",
            Self::Robot => "Robot",
            Self::Alien => "Alien",
            Self::Radio => "Radio",
            Self::Telephone => "Telephone",
            Self::Cave => "Cave",
            Self::Echo => "Echo",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Clean => "Vocal EQ with a soft limiter.",
            Self::Deep => "Lower, heavier voice.",
            Self::Chipmunk => "Higher, squeaky voice.",
            Self::Robot => "Metallic, flat voice.",
            Self::Alien => "Wobbling, strange voice.",
            Self::Radio => "Walkie-talkie.",
            Self::Telephone => "Old phone line.",
            Self::Cave => "Big echoing room.",
            Self::Echo => "Repeats what you say.",
        }
    }

    pub fn shortcut_label(self) -> &'static str {
        match self {
            Self::Clean => "Voice: Clean Mic",
            Self::Deep => "Voice: Deep",
            Self::Chipmunk => "Voice: Chipmunk",
            Self::Robot => "Voice: Robot",
            Self::Alien => "Voice: Alien",
            Self::Radio => "Voice: Radio",
            Self::Telephone => "Voice: Telephone",
            Self::Cave => "Voice: Cave",
            Self::Echo => "Voice: Echo",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeepParams {
    pub volume: f32,
    pub pitch_st: f32,
    pub formant: f32,
}

impl Default for DeepParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            pitch_st: -5.0,
            formant: -20.0,
        }
    }
}

impl DeepParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            pitch_st: clamp_finite(self.pitch_st, -12.0, 0.0, d.pitch_st),
            formant: clamp_finite(self.formant, -50.0, 0.0, d.formant),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChipmunkParams {
    pub volume: f32,
    pub pitch_st: f32,
    pub formant: f32,
}

impl Default for ChipmunkParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            pitch_st: 7.0,
            formant: 25.0,
        }
    }
}

impl ChipmunkParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            pitch_st: clamp_finite(self.pitch_st, 0.0, 12.0, d.pitch_st),
            formant: clamp_finite(self.formant, 0.0, 50.0, d.formant),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RobotParams {
    pub volume: f32,
    pub pitch_st: f32,
    pub metal: f32,
}

impl Default for RobotParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            pitch_st: 0.0,
            metal: 60.0,
        }
    }
}

impl RobotParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            pitch_st: clamp_finite(self.pitch_st, -12.0, 12.0, d.pitch_st),
            metal: clamp_finite(self.metal, 0.0, 100.0, d.metal),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlienParams {
    pub volume: f32,
    pub pitch_st: f32,
    pub wobble_hz: f32,
}

impl Default for AlienParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            pitch_st: 4.0,
            wobble_hz: 6.0,
        }
    }
}

impl AlienParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            pitch_st: clamp_finite(self.pitch_st, -12.0, 12.0, d.pitch_st),
            wobble_hz: clamp_finite(self.wobble_hz, 1.0, 20.0, d.wobble_hz),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RadioParams {
    pub volume: f32,
    pub pitch_st: f32,
    pub static_noise: bool,
    pub end_beep: bool,
}

impl Default for RadioParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            pitch_st: 0.0,
            static_noise: true,
            end_beep: true,
        }
    }
}

impl RadioParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            pitch_st: clamp_finite(self.pitch_st, -12.0, 12.0, d.pitch_st),
            static_noise: self.static_noise,
            end_beep: self.end_beep,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelephoneParams {
    pub volume: f32,
    pub line_quality: f32,
}

impl Default for TelephoneParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            line_quality: 40.0,
        }
    }
}

impl TelephoneParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            line_quality: clamp_finite(self.line_quality, 0.0, 100.0, d.line_quality),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaveParams {
    pub volume: f32,
    pub room_size: f32,
    pub wet: f32,
}

impl Default for CaveParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            room_size: 80.0,
            wet: 45.0,
        }
    }
}

impl CaveParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            room_size: clamp_finite(self.room_size, 0.0, 100.0, d.room_size),
            wet: clamp_finite(self.wet, 0.0, 100.0, d.wet),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EchoParams {
    pub volume: f32,
    pub delay_ms: f32,
    pub repeats: f32,
}

impl Default for EchoParams {
    fn default() -> Self {
        Self {
            volume: 100.0,
            delay_ms: 280.0,
            repeats: 45.0,
        }
    }
}

impl EchoParams {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            volume: clamp_finite(self.volume, 0.0, 150.0, d.volume),
            delay_ms: clamp_finite(self.delay_ms, 50.0, 800.0, d.delay_ms),
            repeats: clamp_finite(self.repeats, 0.0, 90.0, d.repeats),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceParams {
    pub deep: DeepParams,
    pub chipmunk: ChipmunkParams,
    pub robot: RobotParams,
    pub alien: AlienParams,
    pub radio: RadioParams,
    pub telephone: TelephoneParams,
    pub cave: CaveParams,
    pub echo: EchoParams,
}

impl VoiceParams {
    pub fn clamped(self) -> Self {
        Self {
            deep: self.deep.clamped(),
            chipmunk: self.chipmunk.clamped(),
            robot: self.robot.clamped(),
            alien: self.alien.clamped(),
            radio: self.radio.clamped(),
            telephone: self.telephone.clamped(),
            cave: self.cave.clamped(),
            echo: self.echo.clamped(),
        }
    }

    pub fn volume(&self, voice: VoiceId) -> f32 {
        match voice {
            VoiceId::Clean => 100.0,
            VoiceId::Deep => self.deep.volume,
            VoiceId::Chipmunk => self.chipmunk.volume,
            VoiceId::Robot => self.robot.volume,
            VoiceId::Alien => self.alien.volume,
            VoiceId::Radio => self.radio.volume,
            VoiceId::Telephone => self.telephone.volume,
            VoiceId::Cave => self.cave.volume,
            VoiceId::Echo => self.echo.volume,
        }
    }

    pub fn volume_gain(&self, voice: VoiceId) -> f32 {
        if voice.is_clean() {
            1.0
        } else {
            MixerGains::slider_to_linear(self.volume(voice))
        }
    }

    pub fn reset(&mut self, voice: VoiceId) {
        match voice {
            VoiceId::Clean => {}
            VoiceId::Deep => self.deep = DeepParams::default(),
            VoiceId::Chipmunk => self.chipmunk = ChipmunkParams::default(),
            VoiceId::Robot => self.robot = RobotParams::default(),
            VoiceId::Alien => self.alien = AlienParams::default(),
            VoiceId::Radio => self.radio = RadioParams::default(),
            VoiceId::Telephone => self.telephone = TelephoneParams::default(),
            VoiceId::Cave => self.cave = CaveParams::default(),
            VoiceId::Echo => self.echo = EchoParams::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_mockup() {
        let p = VoiceParams::default();
        assert_eq!(p.deep.pitch_st, -5.0);
        assert_eq!(p.deep.formant, -20.0);
        assert_eq!(p.chipmunk.pitch_st, 7.0);
        assert_eq!(p.chipmunk.formant, 25.0);
        assert_eq!(p.robot.metal, 60.0);
        assert_eq!(p.alien.pitch_st, 4.0);
        assert_eq!(p.alien.wobble_hz, 6.0);
        assert!(p.radio.static_noise && p.radio.end_beep);
        assert_eq!(p.telephone.line_quality, 40.0);
        assert_eq!(p.cave.room_size, 80.0);
        assert_eq!(p.cave.wet, 45.0);
        assert_eq!(p.echo.delay_ms, 280.0);
        assert_eq!(p.echo.repeats, 45.0);
        assert_eq!(VoiceId::default(), VoiceId::Clean);
        assert_eq!(VoiceId::ALL.len(), 9);
    }

    #[test]
    fn clamping_handles_out_of_range_and_non_finite() {
        let p = VoiceParams {
            deep: DeepParams {
                pitch_st: 5.0,
                ..DeepParams::default()
            },
            echo: EchoParams {
                delay_ms: f32::NAN,
                ..EchoParams::default()
            },
            cave: CaveParams {
                wet: 900.0,
                ..CaveParams::default()
            },
            robot: RobotParams {
                volume: -4.0,
                ..RobotParams::default()
            },
            ..VoiceParams::default()
        };
        let c = p.clamped();
        assert_eq!(c.deep.pitch_st, 0.0);
        assert_eq!(c.echo.delay_ms, 280.0);
        assert_eq!(c.cave.wet, 100.0);
        assert_eq!(c.robot.volume, 0.0);
    }

    #[test]
    fn reset_restores_one_voice_only() {
        let mut p = VoiceParams {
            deep: DeepParams {
                pitch_st: -12.0,
                ..DeepParams::default()
            },
            robot: RobotParams {
                metal: 10.0,
                ..RobotParams::default()
            },
            ..VoiceParams::default()
        };
        p.reset(VoiceId::Deep);
        assert_eq!(p.deep, DeepParams::default());
        assert_eq!(p.robot.metal, 10.0);
    }

    #[test]
    fn volume_gain_is_unity_for_clean_and_follows_slider_otherwise() {
        let p = VoiceParams::default();
        assert_eq!(p.volume_gain(VoiceId::Clean), 1.0);
        assert!((p.volume_gain(VoiceId::Deep) - 1.0).abs() < 1e-6);
        let loud = VoiceParams {
            deep: DeepParams {
                volume: 150.0,
                ..DeepParams::default()
            },
            ..VoiceParams::default()
        };
        assert!((loud.volume_gain(VoiceId::Deep) - 1.5).abs() < 1e-6);
    }
}
