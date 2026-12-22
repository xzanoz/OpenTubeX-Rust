//! Port of `src/renderer/helpers/player/AutoQualityAbrManager.js`:
//! Shaka's ABR limited to the codecs that Shaka would otherwise keep in
//! the manifest, so automatic quality prefers the same codecs while the
//! resolution menu lists every codec.
//!
//! Caller boundary: Shaka itself stays with the caller (the documented
//! JS bridge). The caller supplies the variant choice
//! (`chooseAutoVariantsWithDisabled`, ported in `video_codec_preference`)
//! as a closure that also captures the current restrictions and
//! Shaka's `meetsRestrictions` check, hands the chosen variants to
//! Shaka's `setVariants`, and asks Shaka to choose when
//! [`AutoQualityAbrManager::choose_variant`] returns `None`. A variant's
//! `key` is its identity across calls (JS object identity); `video_id`
//! is `variant.video?.id`.

/// A manifest variant, as far as this manager reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbrVariant {
    /// Identity of the variant object across `setVariants` calls.
    pub key: u64,
    pub video_id: Option<u64>,
    /// `disabledUntilTime`: positive while Shaka has disabled it.
    pub disabled_until_time: f64,
}

/// What one `setVariants` call decided, for the caller to apply:
/// `auto_variants` go to Shaka, `retried_variants` are reported to
/// `onDisabledVariantsRetried` (when non-empty), and
/// `chosen_video_ids` to `onVariantsChosen` as a set.
#[derive(Clone, Debug, PartialEq)]
pub struct SetVariantsOutcome {
    pub auto_variants: Vec<AbrVariant>,
    pub retried_variants: Vec<AbrVariant>,
    pub chosen_video_ids: Vec<Option<u64>>,
    pub is_low_latency: bool,
}

/// The chooser the caller supplies: given the variants Shaka passed,
/// the keys of every variant of the current manifest (including ones
/// Shaka disabled and left out), and the preferred codecs and decoding
/// attributes, it returns the variants automatic quality chooses from.
/// Restrictions are captured by the closure, as the original reads its
/// stored restrictions when choosing.
pub type ChooseAutoVariants<'a> =
    dyn FnMut(&[AbrVariant], &[u64], &[String], &[String]) -> Vec<AbrVariant> + 'a;

pub struct AutoQualityAbrManager {
    preferred_codecs: Vec<String>,
    preferred_decoding_attributes: Vec<String>,
    /// Every variant of the current manifest, including the ones Shaka
    /// disables for a while, which it leaves out of `setVariants`.
    known_variant_keys: Vec<u64>,
    /// The variants Shaka last passed to `setVariants`, and the disabled
    /// ones offered again since, with the low-latency flag.
    playable_variants: Option<(Vec<AbrVariant>, bool)>,
    auto_variants: Vec<AbrVariant>,
    has_restrictions: bool,
}

impl AutoQualityAbrManager {
    /// `preferred_codecs` and `preferred_decoding_attributes` are the
    /// constructor's lists; the callbacks of the original are the
    /// outcome fields and the `choose_variant` closure here.
    pub fn new(preferred_codecs: Vec<String>, preferred_decoding_attributes: Vec<String>) -> Self {
        Self {
            preferred_codecs,
            preferred_decoding_attributes,
            known_variant_keys: Vec::new(),
            playable_variants: None,
            auto_variants: Vec::new(),
            has_restrictions: false,
        }
    }

    /// Stops: forgets the manifest. The caller stops Shaka's manager.
    pub fn stop(&mut self) {
        self.known_variant_keys.clear();
        self.playable_variants = None;
    }

    /// Shaka passes new restrictions after it updated the variants, so
    /// the variants are chosen again for them. `has_restrictions` is
    /// whether the new configuration carries restrictions (the chooser
    /// captures them); the outcome, when there are playable variants,
    /// is applied like a `setVariants` outcome. The caller also
    /// configures Shaka's manager.
    pub fn configure(
        &mut self,
        has_restrictions: bool,
        choose: &mut ChooseAutoVariants<'_>,
    ) -> Option<SetVariantsOutcome> {
        self.has_restrictions = has_restrictions;
        let (variants, is_low_latency) = self.playable_variants.clone()?;
        // Leave out the variants Shaka disabled since.
        let variants: Vec<AbrVariant> = variants
            .into_iter()
            .filter(|variant| {
                variant.disabled_until_time.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
            })
            .collect();
        Some(self.set_variants(variants, is_low_latency, choose))
    }

    pub fn has_restrictions(&self) -> bool {
        self.has_restrictions
    }

    pub fn set_variants(
        &mut self,
        variants: Vec<AbrVariant>,
        is_low_latency: bool,
        choose: &mut ChooseAutoVariants<'_>,
    ) -> SetVariantsOutcome {
        for variant in &variants {
            if !self.known_variant_keys.contains(&variant.key) {
                self.known_variant_keys.push(variant.key);
            }
        }
        let mut auto_variants = choose(
            &variants,
            &self.known_variant_keys,
            &self.preferred_codecs,
            &self.preferred_decoding_attributes,
        );
        // Shaka leaves disabled variants out of its tracks, which would
        // hide the active quality while one plays, so the variants
        // offered again are enabled.
        let mut retried_variants = Vec::new();
        for variant in &mut auto_variants {
            if variant.disabled_until_time > 0.0 {
                variant.disabled_until_time = 0.0;
                retried_variants.push(*variant);
            }
        }
        // Once enabled, a configuration change would no longer find them
        // in the variants Shaka passed.
        let mut playable = variants;
        playable.extend_from_slice(&retried_variants);
        self.playable_variants = Some((playable, is_low_latency));
        let mut chosen_video_ids: Vec<Option<u64>> = Vec::new();
        for variant in &auto_variants {
            if !chosen_video_ids.contains(&variant.video_id) {
                chosen_video_ids.push(variant.video_id);
            }
        }
        self.auto_variants = auto_variants.clone();
        SetVariantsOutcome {
            auto_variants,
            retried_variants,
            chosen_video_ids,
            is_low_latency,
        }
    }

    /// The variants automatic quality currently chooses from.
    pub fn auto_variants(&self) -> &[AbrVariant] {
        &self.auto_variants
    }

    /// Shaka asks for an initial selection only when playback starts. A
    /// chosen quality starts with its own variant there, instead of
    /// Shaka's estimate being replaced once the first segments of
    /// another one were requested. `None` leaves the choice to Shaka.
    pub fn choose_variant(
        &self,
        initial_selection: bool,
        choose_start_variant: impl FnOnce(&[AbrVariant]) -> Option<AbrVariant>,
    ) -> Option<AbrVariant> {
        if initial_selection {
            if let Some(variant) = choose_start_variant(&self.auto_variants) {
                return Some(variant);
            }
        }
        None
    }
}

/// Without `changeType`, Shaka only lets ABR switch between variants in
/// the codec of the first one, so it has to keep choosing the codecs
/// itself. Mirrors Shaka's default device check, which isn't exported.
/// Each argument is whether that constructor exists and its prototype
/// has a `changeType` function; `ManagedSourceBuffer` wins when present,
/// even without `changeType`.
pub fn supports_smooth_codec_switching(
    managed_source_buffer: Option<bool>,
    source_buffer: Option<bool>,
) -> bool {
    managed_source_buffer.or(source_buffer).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variant(key: u64, video_id: Option<u64>, disabled_until_time: f64) -> AbrVariant {
        AbrVariant {
            key,
            video_id,
            disabled_until_time,
        }
    }

    fn manager() -> AutoQualityAbrManager {
        AutoQualityAbrManager::new(vec!["av01".to_string()], vec!["hdr".to_string()])
    }

    #[test]
    fn set_variants_tracks_known_and_retries_disabled() {
        let mut manager = manager();
        // The chooser offers everything it is given plus a disabled
        // variant from the known set, as the real one may.
        let mut choose =
            |variants: &[AbrVariant], known: &[u64], codecs: &[String], _attrs: &[String]| {
                assert_eq!(codecs, ["av01"]);
                assert!(known.contains(&1) && known.contains(&2));
                let mut chosen = variants.to_vec();
                chosen.push(variant(3, Some(30), 99.0));
                chosen
            };
        let outcome = manager.set_variants(
            vec![variant(1, Some(10), 0.0), variant(2, Some(10), 0.0)],
            false,
            &mut choose,
        );
        // The retried variant is enabled in the chosen list.
        assert_eq!(outcome.auto_variants[2].disabled_until_time, 0.0);
        assert_eq!(outcome.retried_variants, vec![variant(3, Some(30), 0.0)]);
        // Chosen video IDs are a set: the duplicate 10 appears once.
        assert_eq!(outcome.chosen_video_ids, vec![Some(10), Some(30)]);
        assert_eq!(manager.auto_variants(), outcome.auto_variants.as_slice());
    }

    #[test]
    fn configure_rechooses_without_newly_disabled() {
        let mut manager = manager();
        let mut passthrough =
            |variants: &[AbrVariant], _: &[u64], _: &[String], _: &[String]| variants.to_vec();
        // Nothing playable yet: configure only stores restrictions.
        assert_eq!(manager.configure(true, &mut passthrough), None);
        assert!(manager.has_restrictions());

        manager.set_variants(
            vec![variant(1, Some(10), 0.0), variant(2, Some(20), 0.0)],
            true,
            &mut passthrough,
        );
        // Shaka disabled variant 2 after passing it; the playable list
        // the manager kept still has it enabled, so simulate that by
        // re-setting with it disabled and a chooser that retries it.
        let mut retry = |variants: &[AbrVariant], _: &[u64], _: &[String], _: &[String]| {
            let mut chosen = variants.to_vec();
            chosen.push(variant(2, Some(20), 50.0));
            chosen
        };
        manager.set_variants(vec![variant(1, Some(10), 0.0)], true, &mut retry);
        // Configure re-chooses from the playable variants (1 and the
        // re-enabled 2), keeping the low-latency flag.
        let outcome = manager.configure(false, &mut passthrough).unwrap();
        assert_eq!(
            outcome
                .auto_variants
                .iter()
                .map(|v| v.key)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert!(outcome.is_low_latency);
        assert!(!manager.has_restrictions());

        manager.stop();
        assert_eq!(manager.configure(true, &mut passthrough), None);
    }

    #[test]
    fn initial_selection_prefers_the_chosen_start_variant() {
        let mut manager = manager();
        let mut passthrough =
            |variants: &[AbrVariant], _: &[u64], _: &[String], _: &[String]| variants.to_vec();
        manager.set_variants(vec![variant(1, Some(10), 0.0)], false, &mut passthrough);
        assert_eq!(
            manager.choose_variant(true, |auto| auto.first().copied()),
            Some(variant(1, Some(10), 0.0))
        );
        // No start variant, or not the initial selection: Shaka chooses.
        assert_eq!(manager.choose_variant(true, |_| None), None);
        assert_eq!(
            manager.choose_variant(false, |auto| auto.first().copied()),
            None
        );
    }

    #[test]
    fn smooth_codec_switching_check() {
        assert!(supports_smooth_codec_switching(Some(true), Some(false)));
        // A present ManagedSourceBuffer without changeType does not fall back.
        assert!(!supports_smooth_codec_switching(Some(false), Some(true)));
        assert!(supports_smooth_codec_switching(None, Some(true)));
        assert!(!supports_smooth_codec_switching(None, Some(false)));
        assert!(!supports_smooth_codec_switching(None, None));
    }
}
