use std::collections::VecDeque;

pub const FORM_FACTOR_SPEAKERS: u32 = 1;
pub const FORM_FACTOR_HEADPHONES: u32 = 3;
pub const FORM_FACTOR_HEADSET: u32 = 5;
pub const FORM_FACTOR_DISPLAY: u32 = 9;

pub const MIN_SWITCH_GAP_MS: u64 = 2_000;
pub const FLAP_WINDOW_MS: u64 = 30_000;
pub const FLAP_LIMIT: usize = 2;
pub const BACKOFF_MS: u64 = 300_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputCandidate {
    pub id: String,
    pub name: String,
    pub form_factor: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutputTier {
    Headphones,
    Display,
    Speakers,
    Other,
}

pub fn is_virtual_cable_endpoint(id: &str, name: &str, voise_sink_id: Option<&str>) -> bool {
    if voise_sink_id.is_some_and(|sink| !sink.is_empty() && sink == id) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.contains("vb-audio")
        || lower.contains("cable")
        || lower.contains("voise microphone")
        || lower.contains("voicemod")
}

pub fn output_tier(candidate: &OutputCandidate) -> OutputTier {
    let lower = candidate.name.to_ascii_lowercase();
    let form = candidate.form_factor;

    let headphones = matches!(
        form,
        Some(FORM_FACTOR_HEADPHONES) | Some(FORM_FACTOR_HEADSET)
    ) || lower.contains("headphone")
        || lower.contains("headset")
        || lower.contains("earphone");
    if headphones {
        return OutputTier::Headphones;
    }

    let display = form == Some(FORM_FACTOR_DISPLAY)
        || lower.contains("hdmi")
        || lower.contains("displayport")
        || lower.contains("display")
        || lower.contains("monitor");
    if display {
        return OutputTier::Display;
    }

    if form == Some(FORM_FACTOR_SPEAKERS) || lower.contains("speaker") {
        return OutputTier::Speakers;
    }

    OutputTier::Other
}

pub fn choose_real_output<'a>(
    candidates: &'a [OutputCandidate],
    preferred_id: Option<&str>,
    voise_sink_id: Option<&str>,
) -> Option<&'a OutputCandidate> {
    let is_real = |c: &&OutputCandidate| !is_virtual_cable_endpoint(&c.id, &c.name, voise_sink_id);

    if let Some(preferred) = preferred_id
        && let Some(found) = candidates
            .iter()
            .filter(is_real)
            .find(|c| c.id == preferred)
    {
        return Some(found);
    }

    candidates.iter().filter(is_real).min_by_key(|c| output_tier(c))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchPermit {
    Allowed,
    RetryAt(u64),
    BackedOff { until_ms: u64 },
}

#[derive(Debug, Default)]
pub struct SwitchGovernor {
    recent: VecDeque<u64>,
    last_switch_ms: Option<u64>,
    backoff_until_ms: Option<u64>,
}

impl SwitchGovernor {
    pub fn permit(&mut self, now_ms: u64) -> SwitchPermit {
        if let Some(until_ms) = self.backoff_until_ms {
            if now_ms < until_ms {
                return SwitchPermit::BackedOff { until_ms };
            }
            self.backoff_until_ms = None;
        }
        if let Some(last) = self.last_switch_ms {
            let ready_ms = last.saturating_add(MIN_SWITCH_GAP_MS);
            if now_ms < ready_ms {
                return SwitchPermit::RetryAt(ready_ms);
            }
        }
        SwitchPermit::Allowed
    }

    pub fn record_switch(&mut self, now_ms: u64) -> bool {
        self.last_switch_ms = Some(now_ms);
        self.recent.push_back(now_ms);
        while let Some(&oldest) = self.recent.front()
            && now_ms.saturating_sub(oldest) > FLAP_WINDOW_MS
        {
            self.recent.pop_front();
        }
        if self.recent.len() >= FLAP_LIMIT {
            self.recent.clear();
            self.backoff_until_ms = Some(now_ms.saturating_add(BACKOFF_MS));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: &str, name: &str, form_factor: Option<u32>) -> OutputCandidate {
        OutputCandidate {
            id: id.into(),
            name: name.into(),
            form_factor,
        }
    }

    #[test]
    fn detects_virtual_cable_by_name_case_insensitively() {
        assert!(is_virtual_cable_endpoint(
            "a",
            "CABLE Input (VB-Audio Virtual Cable)",
            None
        ));
        assert!(is_virtual_cable_endpoint(
            "a",
            "CABLE In 16ch (VB-Audio Virtual Cable)",
            None
        ));
        assert!(is_virtual_cable_endpoint(
            "a",
            "Speakers (VB-Audio Virtual Cable)",
            None
        ));
        assert!(is_virtual_cable_endpoint("a", "cable input", None));
        assert!(is_virtual_cable_endpoint("a", "Voise Microphone", None));
        assert!(!is_virtual_cable_endpoint(
            "a",
            "Headphones (Realtek(R) Audio)",
            None
        ));
        assert!(!is_virtual_cable_endpoint(
            "a",
            "LG ULTRAGEAR (NVIDIA High Definition Audio)",
            None
        ));
    }

    #[test]
    fn detects_virtual_endpoint_by_voise_sink_id() {
        assert!(is_virtual_cable_endpoint(
            "sink-1",
            "Renamed Output",
            Some("sink-1")
        ));
        assert!(!is_virtual_cable_endpoint(
            "other",
            "Renamed Output",
            Some("sink-1")
        ));
        assert!(!is_virtual_cable_endpoint("", "Renamed Output", Some("")));
    }

    #[test]
    fn tiers_follow_form_factor_and_name() {
        assert_eq!(
            output_tier(&cand("a", "Realtek Output", Some(FORM_FACTOR_HEADPHONES))),
            OutputTier::Headphones
        );
        assert_eq!(
            output_tier(&cand("a", "Realtek Output", Some(FORM_FACTOR_HEADSET))),
            OutputTier::Headphones
        );
        assert_eq!(
            output_tier(&cand("a", "Earphone (USB)", None)),
            OutputTier::Headphones
        );
        assert_eq!(
            output_tier(&cand("a", "Output", Some(FORM_FACTOR_DISPLAY))),
            OutputTier::Display
        );
        assert_eq!(
            output_tier(&cand("a", "LG HDMI (NVIDIA)", None)),
            OutputTier::Display
        );
        assert_eq!(
            output_tier(&cand("a", "Output", Some(FORM_FACTOR_SPEAKERS))),
            OutputTier::Speakers
        );
        assert_eq!(
            output_tier(&cand("a", "Speakers (Realtek(R) Audio)", None)),
            OutputTier::Speakers
        );
        assert_eq!(
            output_tier(&cand("a", "Digital Output (S/PDIF)", Some(8))),
            OutputTier::Other
        );
        assert!(OutputTier::Headphones < OutputTier::Display);
        assert!(OutputTier::Display < OutputTier::Speakers);
        assert!(OutputTier::Speakers < OutputTier::Other);
    }

    #[test]
    fn chooses_headphones_then_display_then_speakers_then_other() {
        let list = vec![
            cand("cable", "CABLE Input (VB-Audio Virtual Cable)", Some(1)),
            cand("other", "Digital Output (S/PDIF)", Some(8)),
            cand("spk", "Speakers (Realtek(R) Audio)", Some(FORM_FACTOR_SPEAKERS)),
            cand("hdmi", "LG ULTRAGEAR (NVIDIA)", Some(FORM_FACTOR_DISPLAY)),
            cand("hp", "Headphones (Realtek(R) Audio)", Some(FORM_FACTOR_HEADPHONES)),
        ];
        assert_eq!(
            choose_real_output(&list, None, None).map(|c| c.id.as_str()),
            Some("hp")
        );
        assert_eq!(
            choose_real_output(&list[..4], None, None).map(|c| c.id.as_str()),
            Some("hdmi")
        );
        assert_eq!(
            choose_real_output(&list[..3], None, None).map(|c| c.id.as_str()),
            Some("spk")
        );
        assert_eq!(
            choose_real_output(&list[..2], None, None).map(|c| c.id.as_str()),
            Some("other")
        );
    }

    #[test]
    fn ties_keep_enumeration_order() {
        let list = vec![
            cand("hp-a", "Headphones (A)", Some(FORM_FACTOR_HEADPHONES)),
            cand("hp-b", "Headphones (B)", Some(FORM_FACTOR_HEADPHONES)),
        ];
        assert_eq!(
            choose_real_output(&list, None, None).map(|c| c.id.as_str()),
            Some("hp-a")
        );
    }

    #[test]
    fn voise_configured_device_wins_when_active_and_real() {
        let list = vec![
            cand("hp", "Headphones (Realtek(R) Audio)", Some(FORM_FACTOR_HEADPHONES)),
            cand("hdmi", "LG ULTRAGEAR (NVIDIA)", Some(FORM_FACTOR_DISPLAY)),
            cand("spk", "Speakers (Realtek(R) Audio)", Some(FORM_FACTOR_SPEAKERS)),
        ];
        assert_eq!(
            choose_real_output(&list, Some("spk"), None).map(|c| c.id.as_str()),
            Some("spk")
        );
        assert_eq!(
            choose_real_output(&list, Some("gone"), None).map(|c| c.id.as_str()),
            Some("hp")
        );
    }

    #[test]
    fn configured_device_is_ignored_when_virtual() {
        let list = vec![
            cand("cable", "CABLE Input (VB-Audio Virtual Cable)", Some(1)),
            cand("spk", "Speakers (Realtek(R) Audio)", Some(FORM_FACTOR_SPEAKERS)),
        ];
        assert_eq!(
            choose_real_output(&list, Some("cable"), None).map(|c| c.id.as_str()),
            Some("spk")
        );
        let renamed = vec![
            cand("renamed", "Monitor Mix", Some(FORM_FACTOR_SPEAKERS)),
            cand("spk", "Speakers (Realtek(R) Audio)", Some(FORM_FACTOR_SPEAKERS)),
        ];
        assert_eq!(
            choose_real_output(&renamed, Some("renamed"), Some("renamed"))
                .map(|c| c.id.as_str()),
            Some("spk")
        );
    }

    #[test]
    fn no_real_device_gives_none() {
        let list = vec![
            cand("c1", "CABLE Input (VB-Audio Virtual Cable)", Some(1)),
            cand("c2", "CABLE In 16ch (VB-Audio Virtual Cable)", Some(1)),
        ];
        assert!(choose_real_output(&list, None, None).is_none());
        assert!(choose_real_output(&[], None, None).is_none());
    }

    #[test]
    fn governor_rate_limits_to_one_switch_per_two_seconds() {
        let mut gov = SwitchGovernor::default();
        assert_eq!(gov.permit(1_000), SwitchPermit::Allowed);
        assert!(!gov.record_switch(1_000));
        assert_eq!(gov.permit(1_500), SwitchPermit::RetryAt(3_000));
        assert_eq!(gov.permit(2_999), SwitchPermit::RetryAt(3_000));
        assert_eq!(gov.permit(3_000), SwitchPermit::Allowed);
    }

    #[test]
    fn governor_backs_off_after_two_switches_within_thirty_seconds() {
        let mut gov = SwitchGovernor::default();
        assert!(!gov.record_switch(0));
        assert!(gov.record_switch(10_000));
        assert_eq!(
            gov.permit(12_000),
            SwitchPermit::BackedOff {
                until_ms: 10_000 + BACKOFF_MS
            }
        );
        assert_eq!(
            gov.permit(10_000 + BACKOFF_MS - 1),
            SwitchPermit::BackedOff {
                until_ms: 10_000 + BACKOFF_MS
            }
        );
        assert_eq!(gov.permit(10_000 + BACKOFF_MS), SwitchPermit::Allowed);
    }

    #[test]
    fn governor_does_not_back_off_when_switches_are_far_apart() {
        let mut gov = SwitchGovernor::default();
        assert!(!gov.record_switch(0));
        assert!(!gov.record_switch(FLAP_WINDOW_MS + 1));
        assert_eq!(gov.permit(FLAP_WINDOW_MS + 5_000), SwitchPermit::Allowed);
        assert!(gov.record_switch(FLAP_WINDOW_MS + 10_000));
    }

    #[test]
    fn governor_starts_fresh_after_backoff_expires() {
        let mut gov = SwitchGovernor::default();
        gov.record_switch(0);
        assert!(gov.record_switch(5_000));
        let resume = 5_000 + BACKOFF_MS;
        assert_eq!(gov.permit(resume), SwitchPermit::Allowed);
        assert!(!gov.record_switch(resume));
        assert!(gov.record_switch(resume + 3_000));
    }
}
