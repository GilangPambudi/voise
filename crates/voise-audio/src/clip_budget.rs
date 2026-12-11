#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipUse<K> {
    pub key: K,
    pub bytes: usize,
    pub last_used: u64,
    pub protected: bool,
}

pub fn pick_evictions<K: Clone>(budget_bytes: usize, clips: &[ClipUse<K>]) -> Vec<K> {
    let mut total = clips
        .iter()
        .fold(0_usize, |sum, clip| sum.saturating_add(clip.bytes));
    if total <= budget_bytes {
        return Vec::new();
    }
    let mut candidates: Vec<&ClipUse<K>> = clips.iter().filter(|clip| !clip.protected).collect();
    candidates.sort_by_key(|clip| clip.last_used);
    let mut evicted = Vec::new();
    for clip in candidates {
        if total <= budget_bytes {
            break;
        }
        total = total.saturating_sub(clip.bytes);
        evicted.push(clip.key.clone());
    }
    evicted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(key: &'static str, bytes: usize, last_used: u64, protected: bool) -> ClipUse<&'static str> {
        ClipUse {
            key,
            bytes,
            last_used,
            protected,
        }
    }

    #[test]
    fn nothing_is_evicted_while_within_budget() {
        let clips = [clip("a", 40, 1, false), clip("b", 60, 2, false)];
        assert!(pick_evictions(100, &clips).is_empty());
        assert!(pick_evictions(1000, &clips).is_empty());
        assert!(pick_evictions(0, &[] as &[ClipUse<&str>]).is_empty());
    }

    #[test]
    fn least_recently_used_clips_go_first() {
        let clips = [
            clip("new", 50, 30, false),
            clip("old", 50, 10, false),
            clip("mid", 50, 20, false),
        ];
        assert_eq!(pick_evictions(100, &clips), vec!["old"]);
        assert_eq!(pick_evictions(50, &clips), vec!["old", "mid"]);
    }

    #[test]
    fn eviction_stops_as_soon_as_the_budget_fits() {
        let clips = [
            clip("a", 30, 1, false),
            clip("b", 30, 2, false),
            clip("c", 30, 3, false),
            clip("d", 30, 4, false),
        ];
        assert_eq!(pick_evictions(70, &clips), vec!["a", "b"]);
        assert_eq!(pick_evictions(90, &clips), vec!["a"]);
    }

    #[test]
    fn protected_clips_are_never_evicted() {
        let clips = [
            clip("playing", 80, 1, true),
            clip("idle", 40, 5, false),
            clip("fresh", 40, 9, true),
        ];
        assert_eq!(pick_evictions(100, &clips), vec!["idle"]);
    }

    #[test]
    fn budget_may_stay_exceeded_when_everything_is_protected() {
        let clips = [clip("a", 80, 1, true), clip("b", 80, 2, true)];
        assert!(pick_evictions(100, &clips).is_empty());
    }

    #[test]
    fn exactly_at_budget_keeps_everything() {
        let clips = [clip("a", 50, 1, false), clip("b", 50, 2, false)];
        assert!(pick_evictions(100, &clips).is_empty());
        assert_eq!(pick_evictions(99, &clips), vec!["a"]);
    }
}
