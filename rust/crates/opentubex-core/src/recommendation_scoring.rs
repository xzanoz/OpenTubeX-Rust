//! Recommendation scoring math, ported from
//! `src/renderer/helpers/recommendations.js`.
//!
//! Caller boundary: tokenization (`Intl.Segmenter`, stopwords,
//! description HTML stripping), history/store access, cooperative
//! scheduling, and profile building stay with the caller, which
//! passes token lists and feature maps in. This module owns the
//! feature weighting, vector normalization, cosine similarity,
//! time decay, weight normalization, the seeded Mulberry32 random
//! source, Gumbel sampling order, and the small ID/number guards.
//! Preserved quirks: title phrases weigh 1.3x their tokens,
//! keywords 1.4, descriptions 0.18, a missing timestamp decays to
//! 0.1 rather than 0, and the random source never returns 0 or 1.

use std::collections::HashMap;

pub const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
pub const TITLE_WEIGHT: f64 = 1.0;
pub const PHRASE_FACTOR: f64 = 1.3;
pub const DESCRIPTION_WEIGHT: f64 = 0.18;
pub const KEYWORDS_WEIGHT: f64 = 1.4;
/// Tokens considered per text when building features.
pub const MAX_FEATURE_TOKENS: usize = 80;

/// A finite, non-negative number; anything else is 0. The caller
/// maps JS numbers/strings through `Number(...)` first.
pub fn number(value: Option<f64>) -> f64 {
    match value {
        Some(v) if v.is_finite() => v.max(0.0),
        _ => 0.0,
    }
}

/// A trimmed ID, empty for non-strings and the `'N/A'` sentinel.
pub fn id(value: Option<&str>) -> &str {
    match value {
        Some(v) if v != "N/A" => v.trim(),
        _ => "",
    }
}

/// Whether a history entry can teach recommendations: a real ID,
/// not external-media (caller decides), and a video if typed.
pub fn valid(video_id: Option<&str>, is_external: bool, kind: Option<&str>) -> bool {
    !id(video_id).is_empty() && !is_external && matches!(kind, None | Some("video"))
}

/// Weighted feature map from already-tokenized title, description,
/// and keywords. Title tokens also add adjacent phrases.
pub fn features(
    title_tokens: &[String],
    description_tokens: &[String],
    keyword_tokens: &[String],
) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    add(&mut out, title_tokens, TITLE_WEIGHT, true);
    add(&mut out, description_tokens, DESCRIPTION_WEIGHT, false);
    add(&mut out, keyword_tokens, KEYWORDS_WEIGHT, false);
    out
}

fn add(features: &mut HashMap<String, f64>, tokens: &[String], weight: f64, phrases: bool) {
    let tokens = &tokens[..tokens.len().min(MAX_FEATURE_TOKENS)];
    let mut seen: Vec<&String> = Vec::new();
    for token in tokens {
        if !seen.contains(&token) {
            seen.push(token);
            *features.entry(token.clone()).or_insert(0.0) += weight;
        }
    }
    if phrases {
        for pair in tokens.windows(2) {
            *features
                .entry(format!("{} {}", pair[0], pair[1]))
                .or_insert(0.0) += weight * PHRASE_FACTOR;
        }
    }
}

/// Unit-length copy; a zero vector stays all zeros.
pub fn normalize(vector: &HashMap<String, f64>) -> HashMap<String, f64> {
    let length = vector.values().map(|v| v * v).sum::<f64>().sqrt();
    if length == 0.0 {
        vector.keys().map(|k| (k.clone(), 0.0)).collect()
    } else {
        let inv = 1.0 / length;
        vector.iter().map(|(k, v)| (k.clone(), v * inv)).collect()
    }
}

pub fn sum_into(target: &mut HashMap<String, f64>, source: &HashMap<String, f64>, weight: f64) {
    for (key, value) in source {
        *target.entry(key.clone()).or_insert(0.0) += value * weight;
    }
}

/// Cosine similarity clamped to 0..=1; empty vectors score 0.
pub fn cosine(a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (small, large) = if a.len() > b.len() { (b, a) } else { (a, b) };
    let score: f64 = small
        .iter()
        .filter_map(|(key, value)| large.get(key).map(|other| value * other))
        .sum();
    score.clamp(0.0, 1.0)
}

/// Half-life decay over `days`; a missing/zero timestamp is 0.1,
/// and future timestamps do not grow past 1.
pub fn decay(at: Option<f64>, now: f64, days: f64) -> f64 {
    match at {
        Some(at) if at != 0.0 => 2f64.powf(-(now - number(Some(at))).max(0.0) / (days * DAY_MS)),
        _ => 0.1,
    }
}

/// Weights scaled so the maximum is 1; all-zero stays all zero.
pub fn normalized_weights(weights: &HashMap<String, f64>) -> HashMap<String, f64> {
    let maximum = weights.values().copied().fold(0.0, f64::max);
    if maximum == 0.0 {
        weights.keys().map(|k| (k.clone(), 0.0)).collect()
    } else {
        let inv = 1.0 / maximum;
        weights.iter().map(|(k, v)| (k.clone(), v * inv)).collect()
    }
}

/// Mulberry32: a feed's round reproduces its sample when reranked.
/// Returns values in (0, 1), never exactly 0 or 1.
pub struct SeededRandom {
    state: u32,
}

impl SeededRandom {
    pub fn new(seed: Option<f64>) -> Self {
        Self {
            state: number(seed).floor() as u32,
        }
    }

    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6D2B_79F5);
        let mut t = (self.state ^ (self.state >> 15)).wrapping_mul(1 | self.state);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t));
        (f64::from(t ^ (t >> 14)) + 1.0) / 4_294_967_297.0
    }
}

/// Gumbel noise turns an argmax over log weights into sampling
/// proportional to weight.
pub fn gumbel(random_value: f64) -> f64 {
    -(-random_value.ln()).ln()
}

/// Indices of `weights` in sampled order, proportional to weight.
pub fn sample_order(weights: &[f64], random: &mut SeededRandom) -> Vec<usize> {
    let mut keyed: Vec<(f64, usize)> = weights
        .iter()
        .enumerate()
        .map(|(i, weight)| (weight.ln() + gumbel(random.next_f64()), i))
        .collect();
    // JS sort is stable; NaN keys (zero/negative weights) compare
    // equal there, so keep original order for incomparable keys.
    keyed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    keyed.into_iter().map(|(_, i)| i).collect()
}

/// Subscription channel IDs: strings as-is, objects by `id`,
/// empties and non-strings dropped. `None` is a non-string entry.
pub fn subscription_ids(subscriptions: &[Option<&str>]) -> Vec<String> {
    subscriptions
        .iter()
        .filter_map(|channel| match channel {
            Some(id) if !id.is_empty() => Some(id.to_string()),
            _ => None,
        })
        .collect()
}

/// Indices of the first `limit` learning entries: valid and visible,
/// history already sorted by recency.
pub fn learning_entry_indices(
    entries: &[(Option<&str>, bool, Option<&str>, bool)],
    limit: usize,
) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, (video_id, is_external, kind, visible)) in entries.iter().enumerate() {
        if !valid(*video_id, *is_external, *kind) || !visible {
            continue;
        }
        out.push(i);
        if out.len() >= limit {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn guards_match_source() {
        assert_eq!(number(Some(-3.0)), 0.0);
        assert_eq!(number(Some(f64::NAN)), 0.0);
        assert_eq!(number(None), 0.0);
        assert_eq!(id(Some(" abc ")), "abc");
        assert_eq!(id(Some("N/A")), "");
        assert!(valid(Some("x"), false, None));
        assert!(!valid(Some("x"), true, None));
        assert!(!valid(Some("x"), false, Some("short")));
    }

    #[test]
    fn features_weight_title_phrases_keywords_description() {
        let f = features(
            &tokens(&["rust", "rust", "lang"]),
            &tokens(&["rust"]),
            &tokens(&["rust"]),
        );
        // Title dedupes: 1 + description 0.18 + keywords 1.4.
        assert!((f["rust"] - 2.58).abs() < 1e-9);
        assert!((f["rust rust"] - 1.3).abs() < 1e-9);
        assert!((f["rust lang"] - 1.3).abs() < 1e-9);
        assert_eq!(f["lang"], 1.0);
    }

    #[test]
    fn normalize_cosine_and_weights() {
        let v: HashMap<String, f64> = [("a".into(), 3.0), ("b".into(), 4.0)].into();
        let n = normalize(&v);
        assert!((n["a"] - 0.6).abs() < 1e-9);
        assert!((cosine(&n, &n) - 1.0).abs() < 1e-9);
        assert_eq!(cosine(&HashMap::new(), &n), 0.0);
        let w = normalized_weights(&v);
        assert_eq!(w["b"], 1.0);
        assert_eq!(w["a"], 0.75);
    }

    #[test]
    fn decay_half_life_and_missing() {
        assert_eq!(decay(None, 1000.0, 7.0), 0.1);
        assert_eq!(decay(Some(0.0), 1000.0, 7.0), 0.1);
        let now = 100.0 * DAY_MS;
        assert!((decay(Some(now - 7.0 * DAY_MS), now, 7.0) - 0.5).abs() < 1e-9);
        assert_eq!(decay(Some(now + DAY_MS), now, 7.0), 1.0);
    }

    #[test]
    fn seeded_random_is_reproducible_and_open_interval() {
        let mut a = SeededRandom::new(Some(42.0));
        let mut b = SeededRandom::new(Some(42.0));
        for _ in 0..100 {
            let (x, y) = (a.next_f64(), b.next_f64());
            assert_eq!(x, y);
            assert!(x > 0.0 && x < 1.0);
        }
        let mut c = SeededRandom::new(Some(1.0));
        let order = sample_order(&[0.001, 1000.0], &mut c);
        assert_eq!(order.len(), 2);
    }

    #[test]
    fn subscription_and_learning_selection() {
        assert_eq!(
            subscription_ids(&[Some("a"), None, Some("")]),
            vec!["a".to_string()]
        );
        let entries = [
            (Some("a"), false, None, true),
            (Some("b"), true, None, true),
            (Some("c"), false, None, false),
            (Some("d"), false, Some("video"), true),
        ];
        assert_eq!(learning_entry_indices(&entries, 1), vec![0]);
        assert_eq!(learning_entry_indices(&entries, 1000), vec![0, 3]);
    }
}
