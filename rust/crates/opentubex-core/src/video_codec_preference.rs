//! Port of `src/renderer/helpers/player/videoCodecPreference.js`.
//! Tests mirror `tests/unit/video-codec-preference.test.mjs`; where that
//! test runs Shaka itself, the expected selections are embedded instead.

/// Shaka counts matching entries, so repeat `powerEfficient` intentionally
/// to give hardware decoding two points and smoothness one. This keeps
/// software AV1 from tying with hardware VP9 while preserving smoothness as
/// the tie-breaker when both codecs use hardware decoding, or neither does.
pub const PREFERRED_VIDEO_DECODING_ATTRIBUTES: [&str; 3] =
    ["powerEfficient", "powerEfficient", "smooth"];

#[derive(Debug, Clone, PartialEq)]
pub struct VideoCodecPreference {
    pub codec: String,
    pub hdr_level: &'static str,
}

/// Automatic quality filters by codec prefix (see `choose_auto_variants`),
/// but Shaka applies these video preferences by exact match. The final
/// codec-free entry preserves automatic HDR selection when a full codec
/// identifier does not exactly match a prefix, or no codec matches.
pub fn get_video_codec_preferences(preference: &str) -> Vec<VideoCodecPreference> {
    get_codec_prefixes(preference)
        .into_iter()
        .chain([""])
        .map(|codec| VideoCodecPreference {
            codec: codec.to_string(),
            hdr_level: "AUTO",
        })
        .collect()
}

pub fn get_codec_prefixes(preference: &str) -> Vec<&'static str> {
    match preference {
        "av1" => vec!["av01"],
        "vp9" => vec!["vp09", "vp9"],
        "h264" => vec!["avc1"],
        _ => vec![],
    }
}

/// E.g. `av01` for `av01.0.12M.08`.
pub fn get_codec_family(codecs: Option<&str>) -> String {
    let prefix = codecs
        .unwrap_or_default()
        .split('.')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    match prefix.as_str() {
        "avc3" => "avc1".into(),
        "hev1" => "hvc1".into(),
        "vp9" => "vp09".into(),
        _ => prefix,
    }
}

/// Lower is better, as in Shaka.
fn codec_efficiency(codecs: Option<&str>) -> f64 {
    match get_codec_family(codecs).as_str() {
        "avc1" | "vp8" => 1.0,
        "vp09" => 0.9,
        "hvc1" => 0.85,
        "av01" => 0.7,
        _ => 1.0,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoStream {
    pub id: usize,
    pub codecs: String,
    pub bandwidth: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub frame_rate: Option<f64>,
    pub hdr: Option<String>,
    pub fast_switching: Option<bool>,
    /// `dependencyStream.baseOriginalId`
    pub dependency_original_id: Option<String>,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DecodingInfo {
    pub smooth: bool,
    pub power_efficient: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Variant {
    pub id: usize,
    pub video: Option<VideoStream>,
    /// Identity of the audio stream, if any.
    pub audio_id: Option<usize>,
    pub bandwidth: f64,
    /// `decodingInfos[0]`
    pub decoding_info: Option<DecodingInfo>,
    pub disabled_until_time: f64,
    pub allowed_by_application: bool,
    pub allowed_by_key_system: bool,
}

/// The variants that automatic quality chooses from. Shaka normally removes
/// all other variants from the manifest, which also hides them from the
/// resolution menu, so the player turns that off with
/// `streaming.dontChooseCodecs` and only applies this choice to ABR.
/// Mirrors Shaka's unexported `StreamUtils.chooseCodecsAndFilterManifest`:
/// the first preferred codec that is available, then for each width the
/// variants matching the most preferred decoding attributes, then for each
/// resolution the codec of its lowest bitrate stream.
pub fn choose_auto_variants(
    variants: &[Variant],
    preferred_codecs: &[&str],
    preferred_decoding_attributes: &[&str],
) -> Vec<Variant> {
    let mut candidates: Vec<Variant> = variants.to_vec();
    for codec in preferred_codecs {
        let matching: Vec<Variant> = candidates
            .iter()
            .filter(|variant| {
                variant
                    .video
                    .as_ref()
                    .is_some_and(|video| video.codecs.starts_with(codec))
            })
            .cloned()
            .collect();
        if !matching.is_empty() {
            candidates = matching;
            break;
        }
    }

    if !preferred_decoding_attributes.is_empty() {
        let get_score = |variant: &Variant| {
            preferred_decoding_attributes
                .iter()
                .filter(|attribute| match **attribute {
                    "smooth" => variant.decoding_info.is_some_and(|info| info.smooth),
                    "powerEfficient" => variant
                        .decoding_info
                        .is_some_and(|info| info.power_efficient),
                    _ => false,
                })
                .count()
        };
        let mut best_scores: Vec<(f64, usize)> = Vec::new();
        for variant in &candidates {
            let width = variant
                .video
                .as_ref()
                .and_then(|video| video.width)
                .filter(|width| *width != 0.0)
                .unwrap_or(0.0);
            let score = get_score(variant);
            match best_scores.iter_mut().find(|(w, _)| *w == width) {
                Some((_, best)) => *best = (*best).max(score),
                None => best_scores.push((width, score)),
            }
        }
        candidates.retain(|variant| {
            let width = variant
                .video
                .as_ref()
                .and_then(|video| video.width)
                .filter(|width| *width != 0.0)
                .unwrap_or(0.0);
            best_scores
                .iter()
                .find(|(w, _)| *w == width)
                .is_some_and(|(_, best)| get_score(variant) == *best)
        });
    }

    // Unique video streams (by id), lowest bitrate first.
    let mut video_streams: Vec<VideoStream> = Vec::new();
    for variant in &candidates {
        if let Some(video) = &variant.video {
            if !video_streams.iter().any(|stream| stream.id == video.id) {
                video_streams.push(video.clone());
            }
        }
    }
    video_streams.sort_by(|a, b| {
        if let (Some(a_bw), Some(b_bw)) = (a.bandwidth, b.bandwidth) {
            if a_bw != 0.0 && b_bw != 0.0 && a_bw != b_bw {
                return a_bw.total_cmp(&b_bw);
            }
        }
        let (a_width, b_width) = (a.width.unwrap_or(0.0), b.width.unwrap_or(0.0));
        if a_width != b_width {
            return a_width.total_cmp(&b_width);
        }
        codec_efficiency(Some(&a.codecs)).total_cmp(&codec_efficiency(Some(&b.codecs)))
    });

    let mut group_codecs: Vec<(String, String)> = Vec::new();
    let mut chosen_stream_ids: Vec<usize> = Vec::new();
    for stream in &video_streams {
        // JS `Array.join(';')`: undefined/null become empty strings.
        let number = |value: Option<f64>| value.map_or(String::new(), |v| format!("{v}"));
        let mut roles = stream.roles.clone();
        roles.sort();
        let group = [
            number(stream.width),
            number(stream.height),
            format!("{}", stream.frame_rate.unwrap_or(0.0).round()),
            stream.hdr.clone().unwrap_or_default(),
            stream
                .fast_switching
                .map_or(String::new(), |v| v.to_string()),
            stream.dependency_original_id.clone().unwrap_or_default(),
            roles.join("_"),
        ]
        .join(";");
        let codec = get_codec_family(Some(&stream.codecs));
        let chosen = match group_codecs.iter().find(|(g, _)| *g == group) {
            Some((_, existing)) => existing.clone(),
            None => {
                group_codecs.push((group, codec.clone()));
                codec
            }
        };
        if chosen == get_codec_family(Some(&stream.codecs)) {
            chosen_stream_ids.push(stream.id);
        }
    }

    candidates
        .into_iter()
        .filter(|variant| match &variant.video {
            None => true,
            Some(video) => chosen_stream_ids.contains(&video.id),
        })
        .collect()
}

/// Codecs to fall back to once every chosen stream is disabled, cheapest to
/// decode first.
const FALLBACK_CODECS: [&str; 3] = ["avc1", "vp09", "vp9"];

/// `choose_auto_variants` for a playable subset of the manifest. Shaka
/// disables a stream for a while when it drops frames or fails to load, and
/// leaves it out of the playable variants. Choosing from those alone would
/// hand its resolution to another codec, often AV1, the hardest to decode,
/// so the choice is made with the disabled variants and then limited to the
/// playable ones. Automatic quality then drops to another resolution of the
/// same codec, as with Shaka's own codec filtering. Only when every chosen
/// stream is disabled does it fall back to another codec, the cheapest to
/// decode first.
///
/// Failed requests and dropped frames disable one stream after another, and
/// once none within the ABR restrictions is left, Shaka ignores them, so
/// automatic quality would climb above the quality limit on metered
/// networks. The cheapest disabled stream within the restrictions is
/// offered again instead, the one Shaka's own fallback would choose
/// without them.
pub fn choose_auto_variants_with_disabled(
    playable_variants: &[Variant],
    known_variants: &[Variant],
    preferred_codecs: &[&str],
    preferred_decoding_attributes: &[&str],
    meets_restrictions: impl Fn(&Variant) -> bool,
) -> Vec<Variant> {
    let is_playable = |variant: &Variant| playable_variants.iter().any(|p| p.id == variant.id);
    let candidates: Vec<Variant> = known_variants
        .iter()
        .filter(|variant| {
            is_playable(variant)
                || (variant.disabled_until_time > 0.0
                    && variant.allowed_by_application
                    && variant.allowed_by_key_system)
        })
        .cloned()
        .collect();
    let chosen_video_ids: Vec<Option<usize>> =
        choose_auto_variants(&candidates, preferred_codecs, preferred_decoding_attributes)
            .iter()
            .map(|variant| variant.video.as_ref().map(|video| video.id))
            .collect();
    let chosen: Vec<Variant> = playable_variants
        .iter()
        .filter(|variant| match &variant.video {
            None => true,
            Some(video) => chosen_video_ids.contains(&Some(video.id)),
        })
        .cloned()
        .collect();
    let auto_variants = if chosen.iter().any(|variant| variant.video.is_some()) {
        chosen
    } else {
        let codecs: Vec<&str> = preferred_codecs
            .iter()
            .copied()
            .chain(FALLBACK_CODECS)
            .collect();
        choose_auto_variants(playable_variants, &codecs, preferred_decoding_attributes)
    };

    let video_variants: Vec<&Variant> = auto_variants
        .iter()
        .filter(|variant| variant.video.is_some())
        .collect();
    if video_variants.is_empty() || video_variants.iter().any(|v| meets_restrictions(v)) {
        return auto_variants;
    }
    // Keep the audio of the playable variants, which follow the chosen
    // language and role. Streams that failed to append stay disabled.
    let audio_ids: Vec<Option<usize>> = playable_variants.iter().map(|v| v.audio_id).collect();
    let disabled_within: Vec<Variant> = candidates
        .iter()
        .filter(|variant| {
            !is_playable(variant)
                && variant.disabled_until_time.is_finite()
                && variant.video.is_some()
                && chosen_video_ids.contains(&variant.video.as_ref().map(|video| video.id))
                && audio_ids.contains(&variant.audio_id)
                && meets_restrictions(variant)
        })
        .cloned()
        .collect();
    if disabled_within.is_empty() {
        return auto_variants;
    }
    let cheapest = disabled_within
        .iter()
        .reduce(|best, variant| {
            if variant.bandwidth < best.bandwidth {
                variant
            } else {
                best
            }
        })
        .unwrap();
    let cheapest_video_id = cheapest.video.as_ref().map(|video| video.id);
    auto_variants
        .into_iter()
        .chain(
            disabled_within
                .into_iter()
                .filter(|variant| variant.video.as_ref().map(|v| v.id) == cheapest_video_id),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variant(id: usize, codecs: &str) -> Variant {
        Variant {
            id,
            video: Some(VideoStream {
                id,
                codecs: codecs.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn codecs_of(variants: &[Variant]) -> Vec<String> {
        variants
            .iter()
            .map(|v| v.video.as_ref().unwrap().codecs.clone())
            .collect()
    }

    #[test]
    fn selects_the_requested_codec_and_falls_back_when_it_is_absent() {
        // Shaka's choosePreferredCodecs with these preferences, as asserted
        // in the JS test.
        let variants: Vec<Variant> = ["av01.0.09M.08", "vp9", "avc1.64002a"]
            .iter()
            .enumerate()
            .map(|(id, codecs)| variant(id, codecs))
            .collect();
        let choose = |available: &[Variant], preference: &str| {
            let codecs: Vec<String> = get_video_codec_preferences(preference)
                .into_iter()
                .map(|entry| entry.codec)
                .filter(|codec| !codec.is_empty())
                .collect();
            let refs: Vec<&str> = codecs.iter().map(String::as_str).collect();
            choose_auto_variants(available, &refs, &[])
        };
        assert_eq!(codecs_of(&choose(&variants, "vp9")), ["vp9"]);
        assert_eq!(codecs_of(&choose(&variants, "h264")), ["avc1.64002a"]);
        // Shaka keeps every variant when the preference is absent (JS test);
        // `choose_auto_variants` then still picks one codec per resolution,
        // here all three share the same (empty) resolution group.
        assert_eq!(codecs_of(&choose(&variants[1..], "av1")), ["vp9"]);
        assert_eq!(codecs_of(&choose(&variants, "auto")), ["av01.0.09M.08"]);
        // Full codec identifiers retain the codec-free HDR entry.
        assert_eq!(
            get_video_codec_preferences("vp9")
                .iter()
                .map(|entry| (entry.codec.as_str(), entry.hdr_level))
                .collect::<Vec<_>>(),
            [("vp09", "AUTO"), ("vp9", "AUTO"), ("", "AUTO")]
        );
    }

    #[test]
    fn auto_prefers_hardware_decoding_over_lower_bitrate_software() {
        let make = |smooth: [bool; 3], power: [bool; 3]| -> Vec<Variant> {
            [
                ("av01.0.09M.08", 1_270_300.0),
                ("vp9", 1_914_862.0),
                ("avc1.64002A", 3_819_357.0),
            ]
            .iter()
            .enumerate()
            .map(|(id, (codecs, bitrate))| Variant {
                id,
                video: Some(VideoStream {
                    id,
                    codecs: codecs.to_string(),
                    bandwidth: Some(*bitrate),
                    width: Some(1920.0),
                    height: Some(1080.0),
                    frame_rate: Some(60.0),
                    ..Default::default()
                }),
                decoding_info: Some(DecodingInfo {
                    smooth: smooth[id],
                    power_efficient: power[id],
                }),
                ..Default::default()
            })
            .collect()
        };
        let variants = make([true, false, false], [false, true, true]);
        let chosen = choose_auto_variants(&variants, &[], &PREFERRED_VIDEO_DECODING_ATTRIBUTES);
        assert_eq!(codecs_of(&chosen), ["vp9"]);
        // An explicit preference still wins.
        let explicit =
            choose_auto_variants(&variants, &["av01"], &PREFERRED_VIDEO_DECODING_ATTRIBUTES);
        assert_eq!(codecs_of(&explicit), ["av01.0.09M.08"]);
        // Software-only devices remain playable.
        let software = make([true; 3], [false; 3]);
        assert!(
            !choose_auto_variants(&software, &[], &PREFERRED_VIDEO_DECODING_ATTRIBUTES).is_empty()
        );
    }

    #[test]
    fn auto_uses_smoothness_to_break_ties_between_power_efficient_codecs() {
        let variants: Vec<Variant> = [
            ("av01.0.09M.08", 1_270_300.0, false),
            ("vp9", 1_914_862.0, true),
        ]
        .iter()
        .enumerate()
        .map(|(id, (codecs, bitrate, smooth))| Variant {
            id,
            video: Some(VideoStream {
                id,
                codecs: codecs.to_string(),
                bandwidth: Some(*bitrate),
                width: Some(1920.0),
                height: Some(1080.0),
                frame_rate: Some(60.0),
                ..Default::default()
            }),
            decoding_info: Some(DecodingInfo {
                smooth: *smooth,
                power_efficient: true,
            }),
            ..Default::default()
        })
        .collect();
        let chosen = choose_auto_variants(&variants, &[], &PREFERRED_VIDEO_DECODING_ATTRIBUTES);
        assert_eq!(codecs_of(&chosen), ["vp9"]);
    }

    #[test]
    fn auto_chooses_the_same_variants_shaka_keeps_in_the_manifest() {
        // YouTube-like formats; expected ids are what Shaka's
        // chooseCodecsAndFilterManifest keeps (asserted in the JS test).
        let formats: [(&str, f64, f64, f64, f64, &str); 17] = [
            ("av01.0.00M.08", 256.0, 144.0, 30.0, 30e3, "SDR"),
            ("vp9", 256.0, 144.0, 30.0, 60e3, "SDR"),
            ("avc1.4D400C", 256.0, 144.0, 30.0, 50e3, "SDR"),
            ("av01.0.04M.08", 854.0, 480.0, 30.0, 120e3, "SDR"),
            ("vp9", 854.0, 480.0, 30.0, 180e3, "SDR"),
            ("avc1.4D401F", 854.0, 480.0, 30.0, 300e3, "SDR"),
            ("av01.0.08M.08", 1280.0, 720.0, 60.0, 250e3, "SDR"),
            ("vp9", 1280.0, 720.0, 60.0, 400e3, "SDR"),
            ("avc1.640020", 1280.0, 720.0, 60.0, 800e3, "SDR"),
            ("vp9", 1280.0, 720.0, 30.0, 350e3, "SDR"),
            ("avc1.64001F", 1280.0, 720.0, 30.0, 550e3, "SDR"),
            ("av01.0.09M.08", 1920.0, 1080.0, 60.0, 500e3, "SDR"),
            ("vp9", 1920.0, 1080.0, 60.0, 650e3, "SDR"),
            ("avc1.64002A", 1920.0, 1080.0, 60.0, 1.5e6, "SDR"),
            ("av01.0.13M.08", 3840.0, 2160.0, 60.0, 2.5e6, "SDR"),
            ("vp9", 3840.0, 2160.0, 60.0, 3.5e6, "SDR"),
            ("vp09.02.51.10", 3840.0, 2160.0, 60.0, 4e6, "PQ"),
        ];
        // (device, preference, with attributes, expected ids)
        let cases: &[(&str, &str, bool, &[usize])] = &[
            ("software", "auto", true, &[0, 3, 6, 9, 11, 14, 16]),
            ("software", "auto", false, &[0, 3, 6, 9, 11, 14, 16]),
            ("software", "av1", true, &[0, 3, 6, 11, 14]),
            ("software", "vp9", true, &[16]),
            ("software", "h264", true, &[2, 5, 8, 10, 13]),
            ("noAv1", "auto", true, &[2, 4, 7, 9, 12, 15, 16]),
            ("noAv1", "auto", false, &[0, 3, 6, 9, 11, 14, 16]),
            ("hardware", "auto", true, &[0, 3, 6, 9, 11, 14, 16]),
            ("av1Below4k", "auto", true, &[0, 3, 6, 9, 11, 15, 16]),
            ("av1Below4k", "auto", false, &[0, 3, 6, 9, 11, 14, 16]),
        ];
        for (device, preference, with_attributes, expected) in cases {
            let variants: Vec<Variant> = formats
                .iter()
                .enumerate()
                .map(
                    |(id, (codecs, width, height, frame_rate, bandwidth, hdr))| {
                        let (smooth, power_efficient) = match *device {
                            "software" => (true, false),
                            "noAv1" => (true, !codecs.starts_with("av01")),
                            "av1Below4k" => (
                                *height < 2160.0,
                                !codecs.starts_with("av01") || *height < 2160.0,
                            ),
                            _ => (true, true),
                        };
                        Variant {
                            id,
                            video: Some(VideoStream {
                                id,
                                codecs: codecs.to_string(),
                                bandwidth: Some(*bandwidth),
                                width: Some(*width),
                                height: Some(*height),
                                frame_rate: Some(*frame_rate),
                                hdr: Some(hdr.to_string()),
                                ..Default::default()
                            }),
                            decoding_info: Some(DecodingInfo {
                                smooth,
                                power_efficient,
                            }),
                            ..Default::default()
                        }
                    },
                )
                .collect();
            let codecs: Vec<String> = get_video_codec_preferences(preference)
                .into_iter()
                .map(|entry| entry.codec)
                .filter(|codec| !codec.is_empty())
                .collect();
            let refs: Vec<&str> = codecs.iter().map(String::as_str).collect();
            let attributes: &[&str] = if *with_attributes {
                &PREFERRED_VIDEO_DECODING_ATTRIBUTES
            } else {
                &[]
            };
            let mut ids: Vec<usize> = choose_auto_variants(&variants, &refs, attributes)
                .iter()
                .map(|variant| variant.id)
                .collect();
            ids.sort_unstable();
            assert_eq!(ids, *expected, "{device}, {preference}, {with_attributes}");
        }
    }

    #[test]
    fn auto_keeps_the_chosen_codec_when_shaka_disables_its_streams() {
        // A GPU without AV1 decoding, where automatic quality chooses VP9.
        let formats: [(&str, f64, f64, f64); 8] = [
            ("av01.0.04M.08", 854.0, 480.0, 120e3),
            ("vp9", 854.0, 480.0, 180e3),
            ("avc1.4D401F", 854.0, 480.0, 300e3),
            ("av01.0.09M.08", 1920.0, 1080.0, 500e3),
            ("vp9", 1920.0, 1080.0, 650e3),
            ("avc1.64002A", 1920.0, 1080.0, 1.5e6),
            ("av01.0.13M.08", 3840.0, 2160.0, 2.5e6),
            ("vp9", 3840.0, 2160.0, 3.5e6),
        ];
        let mut variants: Vec<Variant> = formats
            .iter()
            .enumerate()
            .map(|(id, (codecs, width, height, bandwidth))| Variant {
                id,
                video: Some(VideoStream {
                    id,
                    codecs: codecs.to_string(),
                    bandwidth: Some(*bandwidth),
                    width: Some(*width),
                    height: Some(*height),
                    frame_rate: Some(30.0),
                    hdr: Some("SDR".into()),
                    ..Default::default()
                }),
                decoding_info: Some(DecodingInfo {
                    smooth: true,
                    power_efficient: !codecs.starts_with("av01"),
                }),
                allowed_by_application: true,
                allowed_by_key_system: true,
                ..Default::default()
            })
            .collect();
        let label = |variants: &[Variant]| -> Vec<String> {
            variants
                .iter()
                .map(|v| {
                    let video = v.video.as_ref().unwrap();
                    format!("{}@{}", video.codecs, video.height.unwrap())
                })
                .collect()
        };
        let choose = |variants: &[Variant]| {
            let playable: Vec<Variant> = variants
                .iter()
                .filter(|v| v.disabled_until_time == 0.0)
                .cloned()
                .collect();
            label(&choose_auto_variants_with_disabled(
                &playable,
                variants,
                &[],
                &PREFERRED_VIDEO_DECODING_ATTRIBUTES,
                |_| true,
            ))
        };
        assert_eq!(choose(&variants), ["vp9@480", "vp9@1080", "vp9@2160"]);
        // Dropped frames disable the 4K VP9 stream.
        variants[7].disabled_until_time = 1.0;
        assert_eq!(choose(&variants), ["vp9@480", "vp9@1080"]);
        // Once every VP9 stream is disabled, fall back to the cheapest codec.
        variants[1].disabled_until_time = 1.0;
        variants[4].disabled_until_time = 1.0;
        assert_eq!(choose(&variants), ["avc1.4D401F@480", "avc1.64002A@1080"]);
        // Streams the application restricts are not kept for later.
        for variant in &mut variants {
            variant.disabled_until_time = 0.0;
        }
        variants[7].allowed_by_application = false;
        let playable: Vec<Variant> = variants
            .iter()
            .filter(|v| v.allowed_by_application)
            .cloned()
            .collect();
        assert_eq!(
            label(&choose_auto_variants_with_disabled(
                &playable,
                &variants,
                &[],
                &PREFERRED_VIDEO_DECODING_ATTRIBUTES,
                |_| true,
            )),
            ["vp9@480", "vp9@1080", "av01.0.13M.08@2160"]
        );
    }

    #[test]
    fn auto_retries_disabled_streams_within_the_abr_restrictions() {
        // Three resolutions, two English audio streams and one German.
        let videos: Vec<VideoStream> = [
            (256.0, 144.0, 100e3),
            (640.0, 360.0, 300e3),
            (1280.0, 720.0, 1e6),
        ]
        .iter()
        .enumerate()
        .map(|(id, (width, height, bandwidth))| VideoStream {
            id,
            codecs: "avc1.4D401F".into(),
            bandwidth: Some(*bandwidth),
            width: Some(*width),
            height: Some(*height),
            frame_rate: Some(30.0),
            hdr: Some("SDR".into()),
            ..Default::default()
        })
        .collect();
        let mut variants: Vec<Variant> = Vec::new();
        for audio_id in [10usize, 11, 12] {
            for video in &videos {
                variants.push(Variant {
                    id: variants.len(),
                    video: Some(video.clone()),
                    audio_id: Some(audio_id),
                    bandwidth: video.bandwidth.unwrap() + 128e3,
                    decoding_info: Some(DecodingInfo {
                        smooth: true,
                        power_efficient: true,
                    }),
                    allowed_by_application: true,
                    allowed_by_key_system: true,
                    ..Default::default()
                });
            }
        }
        // The quality limit on metered networks, 360p (maxPixels 230400).
        let meets = |variant: &Variant| {
            let video = variant.video.as_ref().unwrap();
            video.width.unwrap() * video.height.unwrap() <= 230_400.0
        };
        let choose = |variants: &[Variant]| -> Vec<String> {
            let playable: Vec<Variant> = variants
                .iter()
                .filter(|v| v.disabled_until_time == 0.0 && v.audio_id != Some(12))
                .cloned()
                .collect();
            choose_auto_variants_with_disabled(
                &playable,
                variants,
                &[],
                &PREFERRED_VIDEO_DECODING_ATTRIBUTES,
                meets,
            )
            .iter()
            .map(|v| {
                format!(
                    "{}/{}",
                    v.video.as_ref().unwrap().height.unwrap(),
                    v.audio_id.unwrap()
                )
            })
            .collect()
        };
        let disable = |variants: &mut [Variant], height: f64, until: f64| {
            for variant in variants.iter_mut() {
                if variant.video.as_ref().unwrap().height == Some(height) {
                    variant.disabled_until_time = until;
                }
            }
        };
        disable(&mut variants, 360.0, 1.0);
        assert_eq!(choose(&variants), ["144/10", "720/10", "144/11", "720/11"]);
        // Nothing within the restrictions is left, so the cheapest disabled
        // stream within them is offered again, with the chosen language.
        disable(&mut variants, 144.0, 1.0);
        assert_eq!(choose(&variants), ["720/10", "720/11", "144/10", "144/11"]);
        // Streams that failed to append are not offered again.
        disable(&mut variants, 144.0, f64::INFINITY);
        assert_eq!(choose(&variants), ["720/10", "720/11", "360/10", "360/11"]);
    }
}
