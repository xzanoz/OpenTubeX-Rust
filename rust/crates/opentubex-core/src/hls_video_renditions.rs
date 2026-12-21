//! HLS video renditions, ported from
//! `src/renderer/helpers/player/hlsVideoRenditions.js` (with its
//! `parseHlsMediaAttributes` helper from `hlsAudioTracks.js`).
//! The unit tests below mirror `tests/unit/hls-video-renditions.test.mjs`.

/// Parse the attributes of an `#EXT-X-MEDIA:` line into ordered key/value
/// pairs, values keeping their quotes. Quoted names and URIs can contain
/// commas. A repeated key keeps its first position and its last value, as
/// in the JavaScript `Map`.
fn parse_hls_media_attributes(line: &str) -> Vec<(&str, &str)> {
    let rest = line[13..].trim_end();
    let bytes = rest.as_bytes();
    let mut attributes: Vec<(&str, &str)> = Vec::new();
    let mut from = 0;

    // The JavaScript regex `(?:^|,)([\w-]+)=("[^"]*"|[^,]*)`: a match can
    // only start at the beginning or at a comma.
    while from <= rest.len() {
        let start = if from == 0 {
            0
        } else {
            match rest[from..].find(',') {
                Some(offset) => from + offset + 1,
                None => break,
            }
        };
        let key_end = start
            + rest[start..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(rest.len() - start);
        if key_end == start || bytes.get(key_end) != Some(&b'=') {
            from = start + 1;
            continue;
        }
        let value_start = key_end + 1;
        let value_end = if bytes.get(value_start) == Some(&b'"') {
            match rest[value_start + 1..].find('"') {
                Some(offset) => value_start + 1 + offset + 1,
                None => rest[value_start..]
                    .find(',')
                    .map_or(rest.len(), |offset| value_start + offset),
            }
        } else {
            rest[value_start..]
                .find(',')
                .map_or(rest.len(), |offset| value_start + offset)
        };
        let (key, value) = (&rest[start..key_end], &rest[value_start..value_end]);
        match attributes.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => attributes.push((key, value)),
        }
        from = value_end;
    }

    attributes
}

fn attribute<'a>(attributes: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, value)| *value)
}

/// Twitch gives each quality a VIDEO group of its own and marks the source
/// quality's rendition DEFAULT=NO. A rendition alone in its group isn't
/// chosen over anything, but Shaka still leaves the variants of DEFAULT=NO
/// renditions out of automatic and default quality, so a lone rendition's
/// DEFAULT=YES is rewritten to DEFAULT=NO.
pub fn ignore_lone_hls_video_defaults(manifest: &str) -> String {
    let mut lines: Vec<String> = manifest.split('\n').map(str::to_owned).collect();
    type VideoTag<'a> = (usize, Vec<(&'a str, &'a str)>, Option<&'a str>);
    let mut video_tags: Vec<VideoTag<'_>> = Vec::new();
    let mut group_sizes: Vec<(Option<&str>, usize)> = Vec::new();

    for (index, line) in manifest.split('\n').enumerate() {
        if !line.starts_with("#EXT-X-MEDIA:") {
            continue;
        }
        let attributes = parse_hls_media_attributes(line);
        if attribute(&attributes, "TYPE") != Some("VIDEO") {
            continue;
        }
        let group = attribute(&attributes, "GROUP-ID");
        match group_sizes.iter_mut().find(|(g, _)| *g == group) {
            Some(entry) => entry.1 += 1,
            None => group_sizes.push((group, 1)),
        }
        video_tags.push((index, attributes, group));
    }

    for (index, attributes, group) in video_tags {
        let alone = group_sizes
            .iter()
            .find(|(g, _)| *g == group)
            .is_some_and(|(_, size)| *size == 1);
        if !alone || attribute(&attributes, "DEFAULT") != Some("YES") {
            continue;
        }
        let rebuilt: Vec<String> = attributes
            .iter()
            .map(|(key, value)| {
                let value = if *key == "DEFAULT" { "NO" } else { value };
                format!("{key}={value}")
            })
            .collect();
        lines[index] = format!("#EXT-X-MEDIA:{}", rebuilt.join(","));
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_the_default_flag_of_hls_video_renditions_alone_in_their_group() {
        let lone =
            "#EXT-X-MEDIA:TYPE=VIDEO,GROUP-ID=\"720p30\",NAME=\"720p, URI=x\",AUTOSELECT=YES,DEFAULT=YES";
        let main = "#EXT-X-MEDIA:TYPE=VIDEO,GROUP-ID=\"cam\",NAME=\"Main\",DEFAULT=YES";
        let alternative =
            "#EXT-X-MEDIA:TYPE=VIDEO,GROUP-ID=\"cam\",NAME=\"Side\",DEFAULT=NO,URI=\"side.m3u8\"";
        let audio = "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",NAME=\"TYPE=VIDEO\",DEFAULT=YES";
        let manifest = ["#EXTM3U", lone, main, alternative, audio, ""].join("\n");
        let expected = [
            "#EXTM3U",
            &lone.replace("DEFAULT=YES", "DEFAULT=NO"),
            main,
            alternative,
            audio,
            "",
        ]
        .join("\n");
        assert_eq!(ignore_lone_hls_video_defaults(&manifest), expected);
    }

    #[test]
    fn leaves_a_lone_rendition_that_is_not_default_alone() {
        let manifest = "#EXTM3U\n#EXT-X-MEDIA:TYPE=VIDEO,GROUP-ID=\"720p30\",DEFAULT=NO\n";
        assert_eq!(ignore_lone_hls_video_defaults(manifest), manifest);
    }

    #[test]
    fn treats_renditions_without_a_group_id_as_one_group() {
        // The JavaScript keys group sizes by the missing GROUP-ID too, so a
        // single group-less rendition is alone and two are not.
        let one = "#EXT-X-MEDIA:TYPE=VIDEO,DEFAULT=YES";
        assert_eq!(
            ignore_lone_hls_video_defaults(one),
            "#EXT-X-MEDIA:TYPE=VIDEO,DEFAULT=NO"
        );
        let two = format!("{one}\n{one}");
        assert_eq!(ignore_lone_hls_video_defaults(&two), two);
    }
}
