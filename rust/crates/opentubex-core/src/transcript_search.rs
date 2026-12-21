//! Port of `src/renderer/components/WatchVideoTranscript/transcriptSearch.js`.
//! Returns matching segment indexes instead of segment objects; an empty
//! query returns every index (JS returns the original array).

fn normalize_search_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn filter_transcript_segments(texts: &[&str], query: &str) -> Vec<usize> {
    let normalized_query: Vec<char> = normalize_search_text(query).chars().collect();
    if normalized_query.is_empty() {
        return (0..texts.len()).collect();
    }

    let mut ranges = Vec::with_capacity(texts.len());
    let mut transcript: Vec<char> = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            transcript.push(' ');
        }
        let start = transcript.len();
        transcript.extend(normalize_search_text(text).chars());
        ranges.push((start, transcript.len()));
    }

    // All (possibly overlapping) matches, as JS indexOf stepping by one.
    let mut matches = Vec::new();
    if normalized_query.len() <= transcript.len() {
        for start in 0..=transcript.len() - normalized_query.len() {
            if transcript[start..start + normalized_query.len()] == normalized_query[..] {
                matches.push((start, start + normalized_query.len()));
            }
        }
    }

    let mut match_index = 0;
    let mut result = Vec::new();
    for (index, &(start, end)) in ranges.iter().enumerate() {
        while match_index < matches.len() && matches[match_index].1 <= start {
            match_index += 1;
        }
        if let Some(&(m_start, m_end)) = matches.get(match_index) {
            if m_start < end && m_end > start {
                result.push(index);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEGMENTS: [&str; 3] = [
        "Hello this is just a",
        "test to demonstrate",
        "Another caption",
    ];

    // Mirrors tests/unit/transcript-search.test.mjs.
    #[test]
    fn returns_every_segment_containing_part_of_cross_segment_match() {
        assert_eq!(
            filter_transcript_segments(&SEGMENTS, "just a test"),
            vec![0, 1]
        );
    }

    #[test]
    fn normalizes_whitespace_and_case_across_boundaries() {
        let irregular = ["Hello this  is\njust a", SEGMENTS[1], SEGMENTS[2]];
        assert_eq!(
            filter_transcript_segments(&irregular, "IS  JUST A\nTEST TO"),
            vec![0, 1]
        );
    }

    #[test]
    fn keeps_single_segment_and_empty_query_behavior() {
        assert_eq!(
            filter_transcript_segments(&SEGMENTS, "another caption"),
            vec![2]
        );
        assert_eq!(filter_transcript_segments(&SEGMENTS, "  "), vec![0, 1, 2]);
    }
}
