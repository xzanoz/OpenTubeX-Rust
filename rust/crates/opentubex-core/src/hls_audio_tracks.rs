//! HLS audio track selection, ported from
//! `src/renderer/helpers/player/hlsAudioTracks.js`.

/// The attributes of an `#EXT-X-MEDIA:` tag, in tag order, with quoted
/// values still quoted. A repeated key keeps its first position and takes
/// the last value, as a JavaScript `Map` built from the matches does.
pub fn parse_hls_media_attributes(line: &str) -> Vec<(String, String)> {
    // Quoted names and URIs can contain commas.
    let rest = line.get(13..).unwrap_or("").trim_end();
    let bytes = rest.as_bytes();
    let mut attributes: Vec<(String, String)> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        // The JavaScript pattern is `(?:^|,)([\w-]+)=("[^"]*"|[^,]*)`.
        let key_start = if index == 0 {
            0
        } else if bytes[index] == b',' {
            index + 1
        } else {
            index += 1;
            continue;
        };
        let mut key_end = key_start;
        while key_end < bytes.len()
            && (bytes[key_end].is_ascii_alphanumeric() || matches!(bytes[key_end], b'_' | b'-'))
        {
            key_end += 1;
        }
        if key_end == key_start || bytes.get(key_end) != Some(&b'=') {
            index += 1;
            continue;
        }
        let value_start = key_end + 1;
        let value_end = if bytes.get(value_start) == Some(&b'"') {
            match rest[value_start + 1..].find('"') {
                Some(closing) => value_start + closing + 2,
                None => rest[value_start..]
                    .find(',')
                    .map_or(bytes.len(), |comma| value_start + comma),
            }
        } else {
            rest[value_start..]
                .find(',')
                .map_or(bytes.len(), |comma| value_start + comma)
        };
        let key = &rest[key_start..key_end];
        let value = &rest[value_start..value_end];
        match attributes.iter_mut().find(|(existing, _)| existing == key) {
            Some((_, existing)) => *existing = value.to_owned(),
            None => attributes.push((key.to_owned(), value.to_owned())),
        }
        index = value_end;
    }
    attributes
}

fn attribute<'a>(attributes: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value.as_str())
}

fn set_attribute(attributes: &mut Vec<(String, String)>, key: &str, value: &str) {
    match attributes.iter_mut().find(|(existing, _)| existing == key) {
        Some((_, existing)) => *existing = value.to_owned(),
        None => attributes.push((key.to_owned(), value.to_owned())),
    }
}

/// YouTube can mark every HLS audio rendition DEFAULT=NO. Its content IDs
/// still identify the original track with suffix .4, as in the local API.
pub fn prefer_original_hls_audio(manifest: &str) -> String {
    let mut lines: Vec<String> = manifest.split('\n').map(str::to_owned).collect();
    type AudioTag = (usize, Vec<(String, String)>, String, bool);
    let mut audio_tags: Vec<AudioTag> = Vec::new();
    let mut original_groups: Vec<String> = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        if !line.starts_with("#EXT-X-MEDIA:") {
            continue;
        }
        let attributes = parse_hls_media_attributes(line);
        if attribute(&attributes, "TYPE") != Some("AUDIO") {
            continue;
        }
        let Some(group) = attribute(&attributes, "GROUP-ID").filter(|group| !group.is_empty())
        else {
            continue;
        };
        let group = group.to_owned();
        let original = attribute(&attributes, "YT-EXT-AUDIO-CONTENT-ID")
            .is_some_and(|content_id| content_id.ends_with(".4\""));
        if original && !original_groups.contains(&group) {
            original_groups.push(group.clone());
        }
        audio_tags.push((index, attributes, group, original));
    }

    for (index, mut attributes, group, original) in audio_tags {
        if !original_groups.contains(&group) {
            continue;
        }
        set_attribute(
            &mut attributes,
            "DEFAULT",
            if original { "YES" } else { "NO" },
        );
        if original {
            set_attribute(&mut attributes, "AUTOSELECT", "YES");
        }
        lines[index] = format!(
            "#EXT-X-MEDIA:{}",
            attributes
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join(",")
        );
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_original_hls_audio_within_each_group_and_preserves_quoted_commas() {
        // Mirrors tests/unit/default-audio-track.test.mjs.
        let dub = "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"Arabic, dubbed\",URI=\"ar.m3u8?a=1,b=2\",YT-EXT-AUDIO-CONTENT-ID=\"ar.10\",DEFAULT=YES,AUTOSELECT=YES";
        let original = "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"English original\",YT-EXT-AUDIO-CONTENT-ID=\"en-US.4\",DEFAULT=NO,AUTOSELECT=NO";
        let other_group = dub.replace("\"234\"", "\"233\"");
        let subtitles = "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"234\",DEFAULT=YES";
        let manifest = ["#EXTM3U", dub, original, &other_group, subtitles, ""].join("\n");
        assert_eq!(
            prefer_original_hls_audio(&manifest),
            [
                "#EXTM3U",
                &dub.replace("DEFAULT=YES", "DEFAULT=NO"),
                &original
                    .replace("DEFAULT=NO", "DEFAULT=YES")
                    .replace("AUTOSELECT=NO", "AUTOSELECT=YES"),
                &other_group,
                subtitles,
                "",
            ]
            .join("\n")
        );
    }

    #[test]
    fn leaves_hls_without_youtube_original_track_metadata_unchanged() {
        let manifest = "#EXTM3U\r\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME=\"English original\",DEFAULT=NO\r\n";
        assert_eq!(prefer_original_hls_audio(manifest), manifest);
    }

    #[test]
    fn attributes_keep_quotes_and_last_value_at_first_position() {
        assert_eq!(
            parse_hls_media_attributes(
                "#EXT-X-MEDIA:TYPE=AUDIO,NAME=\"a,b\",DEFAULT=NO,DEFAULT=YES"
            ),
            [
                ("TYPE".to_owned(), "AUDIO".to_owned()),
                ("NAME".to_owned(), "\"a,b\"".to_owned()),
                ("DEFAULT".to_owned(), "YES".to_owned()),
            ]
        );
    }
}
