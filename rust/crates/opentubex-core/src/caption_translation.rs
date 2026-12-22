//! Port of `src/renderer/helpers/player/captionTranslation.js`.
//!
//! Caller boundary: fetching the untranslated track and running the
//! translation service stay with the caller, which passes the SRT text
//! and a synchronous translate callback; the original runs up to four
//! batches in parallel, which changes only callback order, not the
//! result. The cache keeps the original's bound of eight entries and
//! drops a failed translation so the next pick retries. No JavaScript
//! unit test covers this file directly, so the tests follow the branches
//! of the source.

use std::collections::VecDeque;

// A batch whose lines can't be mapped back is spread over its cues by
// length, so its size bounds how far the text can drift from the speech.
pub const MAX_BATCH_CHARACTERS: usize = 1000;
pub const MAX_PARALLEL_REQUESTS: usize = 4;
pub const MAX_CACHED_TRANSLATIONS: usize = 8;

fn query_params(url: &str) -> Vec<(String, String)> {
    let Some((_, rest)) = url.split_once('?') else {
        return Vec::new();
    };
    let query = rest.split('#').next().unwrap_or(rest);
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(name), percent_decode(value))
        })
        .collect()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// Whether the URL is YouTube's subtitle endpoint, as
/// `isYouTubeSubtitleUrl` from `src/youtubeSubtitle.js` checks it.
fn is_youtube_subtitle_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.contains('@') || authority.contains(':') {
        return false;
    }
    authority == "www.youtube.com"
        && path.split(['?', '#']).next() == Some("/api/timedtext")
        && matches!(param(&query_params(url), "fmt"), Some("vtt" | "srt"))
}

/// YouTube refuses `tlang` caption requests without a signed-in account
/// (HTTP 429), so these are translated from the original track instead.
/// Returns the target language, `None` for other requests.
pub fn get_caption_translation_language(url: &str) -> Option<String> {
    if !is_youtube_subtitle_url(url) {
        return None;
    }
    let params = query_params(url);
    let target = param(&params, "tlang").filter(|value| !value.is_empty())?;
    // yt-dlp can name a translation after both languages, e.g. `de-en`
    let source_suffix = format!("-{}", param(&params, "lang").unwrap_or("null"));
    if target.ends_with(&source_suffix) && target != &source_suffix[1..] {
        Some(target[..target.len() - source_suffix.len()].to_string())
    } else {
        Some(target.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptionCue {
    pub start: String,
    pub end: String,
    pub text: String,
}

pub fn parse_srt(text: &str) -> Vec<CaptionCue> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut cues = Vec::new();
    // Blocks are separated by one or more blank lines.
    let mut block: Vec<&str> = Vec::new();
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !block.is_empty() {
                blocks.push(std::mem::take(&mut block));
            }
        } else {
            block.push(line);
        }
    }
    if !block.is_empty() {
        blocks.push(block);
    }
    for lines in blocks {
        let Some(timing) = lines.iter().position(|line| line.contains("-->")) else {
            continue;
        };
        let (start, end) = lines[timing].split_once("-->").expect("timing line");
        let first_word = |value: &str| value.split_whitespace().next().unwrap_or("").to_string();
        cues.push(CaptionCue {
            start: first_word(start),
            end: first_word(end),
            text: lines[timing + 1..].join(" ").trim().to_string(),
        });
    }
    cues
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleFormat {
    Srt,
    Vtt,
}

pub fn serialize_subtitle(cues: &[CaptionCue], format: SubtitleFormat) -> String {
    match format {
        SubtitleFormat::Srt => cues
            .iter()
            .enumerate()
            .map(|(index, cue)| {
                format!(
                    "{}\n{} --> {}\n{}\n",
                    index + 1,
                    cue.start,
                    cue.end,
                    cue.text
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        SubtitleFormat::Vtt => {
            let escape = |text: &str| {
                text.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            };
            let body = cues
                .iter()
                .map(|cue| {
                    format!(
                        "{} --> {}\n{}\n",
                        cue.start.replace(',', "."),
                        cue.end.replace(',', "."),
                        escape(&cue.text)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!("WEBVTT\n\n{body}")
        }
    }
}

// Unpunctuated captions are cut into pieces of about this length instead.
const MAX_SENTENCE_CHARACTERS: usize = 250;

fn ends_sentence(text: &str) -> bool {
    let trimmed = text.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '”' | '’' | '»' | ')' | ']')
    });
    trimmed.ends_with(['.', '!', '?', '…', '。', '！', '？'])
}

/// Automatic captions split sentences across cues, and a translation
/// joins the fragments of a sentence again, so whole sentences are
/// translated. Returns the indices of each sentence's cues. Lengths
/// count UTF-16 code units, as the original's `length` does.
pub fn group_sentences(texts: &[String]) -> Vec<Vec<usize>> {
    let mut sentences = Vec::new();
    let mut sentence = Vec::new();
    let mut length = 0;
    for (index, text) in texts.iter().enumerate() {
        sentence.push(index);
        length += text.encode_utf16().count() + 1;
        if ends_sentence(text) || length >= MAX_SENTENCE_CHARACTERS {
            sentences.push(std::mem::take(&mut sentence));
            length = 0;
        }
    }
    if !sentence.is_empty() {
        sentences.push(sentence);
    }
    sentences
}

fn written_without_spaces(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c as u32,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x309F | 0x30A0..=0x30FF
            | 0x0E00..=0x0E7F | 0x0E80..=0x0EFF | 0x1780..=0x17FF | 0x1000..=0x109F)
    })
}

/// Spreads a translated sentence over its cues in proportion to their
/// original lengths, giving every cue at least one word (or character,
/// for scripts written without spaces, such as Chinese and Thai).
pub fn distribute_text(text: &str, weights: &[usize]) -> Vec<String> {
    let trimmed = text.trim();
    let separator = if trimmed.chars().any(char::is_whitespace) || !written_without_spaces(trimmed)
    {
        " "
    } else {
        ""
    };
    let units: Vec<String> = if separator.is_empty() {
        trimmed.chars().map(|c| c.to_string()).collect()
    } else if trimmed.is_empty() {
        // Splitting an empty string yields one empty unit in the original.
        vec![String::new()]
    } else {
        trimmed.split_whitespace().map(str::to_string).collect()
    };
    if units.len() < weights.len() {
        return weights
            .iter()
            .enumerate()
            .map(|(index, _)| {
                if index == 0 {
                    trimmed.to_string()
                } else {
                    String::new()
                }
            })
            .collect();
    }
    let total: usize = weights.iter().sum();
    let mut cumulative = 0usize;
    let mut used = 0usize;
    weights
        .iter()
        .enumerate()
        .map(|(index, weight)| {
            cumulative += weight;
            let remaining = weights.len() - index - 1;
            let end = if index == weights.len() - 1 {
                units.len()
            } else if total == 0 {
                used + 1
            } else {
                let share =
                    (units.len() as f64 * cumulative as f64 / total as f64).round() as usize;
                share.max(used + 1).min(units.len() - remaining)
            };
            let part = units[used..end].join(separator);
            used = end;
            part
        })
        .collect()
}

/// Translates caption cues a few sentences at a time. `texts` are the
/// cues' non-empty texts; the result is the translated text of each cue,
/// empty for cues the translation got too short for.
pub fn translate_cues<E>(
    texts: &[String],
    mut translate: impl FnMut(&str) -> Result<String, E>,
) -> Result<Vec<String>, E> {
    let mut batches: Vec<Vec<Vec<usize>>> = vec![Vec::new()];
    let mut length = 0;
    for sentence in group_sentences(texts) {
        let sentence_length: usize = sentence
            .iter()
            .map(|index| texts[*index].encode_utf16().count() + 1)
            .sum();
        if !batches.last().expect("a batch exists").is_empty()
            && length + sentence_length > MAX_BATCH_CHARACTERS
        {
            batches.push(Vec::new());
            length = 0;
        }
        batches.last_mut().expect("a batch exists").push(sentence);
        length += sentence_length;
    }

    let mut translated = texts.to_vec();
    for sentences in &batches {
        let sources: Vec<String> = sentences
            .iter()
            .map(|indices| {
                indices
                    .iter()
                    .map(|index| texts[*index].as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        let lines: Vec<String> = translate(&sources.join("\n"))?
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect();
        // Unpunctuated captions come back as one punctuated paragraph.
        let parts: Vec<String> = if lines.len() == sources.len() {
            sentences
                .iter()
                .enumerate()
                .flat_map(|(sentence_index, indices)| {
                    distribute_text(
                        &lines[sentence_index],
                        &indices
                            .iter()
                            .map(|index| texts[*index].encode_utf16().count())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect()
        } else {
            distribute_text(
                &lines.join(" "),
                &sentences
                    .iter()
                    .flatten()
                    .map(|index| texts[*index].encode_utf16().count())
                    .collect::<Vec<_>>(),
            )
        };
        if parts.iter().all(|part| part.is_empty()) {
            continue;
        }
        for (part_index, index) in sentences.iter().flatten().enumerate() {
            translated[*index] = parts[part_index].clone();
        }
    }
    Ok(translated)
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The data URL for a translated track, given the original track's SRT
/// text the caller fetched. `format` is what the caption URL requested.
pub fn build_translated_caption<E>(
    srt: &str,
    format: SubtitleFormat,
    translate: impl FnMut(&str) -> Result<String, E>,
) -> Result<Result<String, String>, E> {
    let mut cues = parse_srt(srt);
    let translatable: Vec<usize> = cues
        .iter()
        .enumerate()
        .filter(|(_, cue)| cue.text.chars().any(char::is_alphanumeric))
        .map(|(index, _)| index)
        .collect();
    if translatable.is_empty() {
        return Ok(Err(
            "The original captions have no text to translate".to_string()
        ));
    }
    let texts: Vec<String> = translatable
        .iter()
        .map(|index| cues[*index].text.clone())
        .collect();
    let translated = translate_cues(&texts, translate)?;
    // A translation with fewer words than its sentence has cues leaves
    // the later ones empty, so the cue holding the text stays up for
    // the whole sentence.
    let mut last_with_text: Option<usize> = None;
    for (position, index) in translatable.iter().enumerate() {
        cues[*index].text = translated[position].clone();
        if !cues[*index].text.is_empty() {
            last_with_text = Some(*index);
        } else if let Some(last) = last_with_text {
            cues[last].end = cues[*index].end.clone();
        }
    }
    let kept: Vec<CaptionCue> = cues
        .into_iter()
        .filter(|cue| !cue.text.is_empty())
        .collect();
    let mime = match format {
        SubtitleFormat::Srt => "text/srt",
        SubtitleFormat::Vtt => "text/vtt",
    };
    Ok(Ok(format!(
        "data:{mime};charset=utf-8,{}",
        encode_uri_component(&serialize_subtitle(&kept, format))
    )))
}

/// Picking the same translation again, or as secondary captions, reuses
/// the result; the oldest entry goes once more than eight are kept.
#[derive(Default)]
pub struct TranslationCache {
    entries: VecDeque<(String, String)>,
}

impl TranslationCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_load<E>(
        &mut self,
        key: &str,
        load: impl FnOnce() -> Result<String, E>,
    ) -> Result<String, E> {
        if let Some((_, value)) = self.entries.iter().find(|(name, _)| name == key) {
            return Ok(value.clone());
        }
        // A failed load is not cached, so the next pick retries.
        let value = load()?;
        self.entries.push_back((key.to_string(), value.clone()));
        if self.entries.len() > MAX_CACHED_TRANSLATIONS {
            self.entries.pop_front();
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn translation_language_comes_from_tlang() {
        let base = "https://www.youtube.com/api/timedtext?v=abc&fmt=vtt&lang=en";
        assert_eq!(get_caption_translation_language(base), None);
        assert_eq!(
            get_caption_translation_language(&format!("{base}&tlang=de")).as_deref(),
            Some("de")
        );
        // yt-dlp names a translation after both languages.
        assert_eq!(
            get_caption_translation_language(&format!("{base}&tlang=de-en")).as_deref(),
            Some("de")
        );
        assert_eq!(
            get_caption_translation_language("https://example.com/api/timedtext?fmt=vtt&tlang=de"),
            None
        );
        assert_eq!(
            get_caption_translation_language(
                "https://www.youtube.com/api/timedtext?fmt=json3&tlang=de"
            ),
            None
        );
    }

    #[test]
    fn srt_round_trips_and_vtt_escapes() {
        let cues = parse_srt(
            "\u{feff}1\n00:00:01,000 --> 00:00:02,000\nHello <world>\n\n2\n00:00:03,000 --> 00:00:04,500 X1:10\nagain\n",
        );
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[1].end, "00:00:04,500");
        assert_eq!(
            serialize_subtitle(&cues, SubtitleFormat::Srt),
            "1\n00:00:01,000 --> 00:00:02,000\nHello <world>\n\n2\n00:00:03,000 --> 00:00:04,500\nagain\n"
        );
        assert!(serialize_subtitle(&cues, SubtitleFormat::Vtt)
            .starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello &lt;world&gt;\n"));
        assert!(parse_srt("no timing here").is_empty());
    }

    #[test]
    fn sentences_group_across_cues() {
        assert_eq!(
            group_sentences(&strings(&["Hello", "world.", "Next one", "here!"])),
            vec![vec![0, 1], vec![2, 3]]
        );
        assert_eq!(group_sentences(&strings(&["unfinished"])), vec![vec![0]]);
    }

    #[test]
    fn distribution_gives_every_cue_a_unit() {
        assert_eq!(
            distribute_text("one two three four", &[10, 10]),
            strings(&["one two", "three four"])
        );
        assert_eq!(distribute_text("only", &[10, 10]), strings(&["only", ""]));
        assert_eq!(
            distribute_text("你好世界", &[2, 2]),
            strings(&["你好", "世界"])
        );
    }

    #[test]
    fn cues_translate_sentence_by_sentence() {
        let texts = strings(&["Hello", "world.", "Goodbye."]);
        let translated = translate_cues(&texts, |batch| {
            assert_eq!(batch, "Hello world.\nGoodbye.");
            Ok::<_, String>("Hallo Welt.\nAuf Wiedersehen.".to_string())
        })
        .expect("translation succeeds");
        assert_eq!(translated, strings(&["Hallo", "Welt.", "Auf Wiedersehen."]));
    }

    #[test]
    fn built_caption_is_a_data_url_and_empty_tracks_fail() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello.\n";
        let url = build_translated_caption(srt, SubtitleFormat::Vtt, |_| {
            Ok::<_, String>("Hallo.".to_string())
        })
        .expect("no service error")
        .expect("caption builds");
        assert!(url.starts_with("data:text/vtt;charset=utf-8,WEBVTT%0A%0A"));
        let empty = build_translated_caption(
            "1\n00:00:01,000 --> 00:00:02,000\n♪\n",
            SubtitleFormat::Srt,
            |_| Ok::<_, String>(String::new()),
        )
        .expect("no service error");
        assert!(empty.is_err());
    }

    #[test]
    fn cache_reuses_and_bounds_entries() {
        let mut cache = TranslationCache::new();
        let mut loads = 0;
        for _ in 0..2 {
            let value = cache
                .get_or_load("de", || {
                    loads += 1;
                    Ok::<_, String>("url".to_string())
                })
                .expect("loads");
            assert_eq!(value, "url");
        }
        assert_eq!(loads, 1);
        for index in 0..MAX_CACHED_TRANSLATIONS {
            cache
                .get_or_load(&format!("k{index}"), || Ok::<_, String>("v".into()))
                .expect("loads");
        }
        // The oldest entry was evicted, so it loads again.
        let mut reloaded = false;
        cache
            .get_or_load("de", || {
                reloaded = true;
                Ok::<_, String>("url".into())
            })
            .expect("loads");
        assert!(reloaded);
    }
}
