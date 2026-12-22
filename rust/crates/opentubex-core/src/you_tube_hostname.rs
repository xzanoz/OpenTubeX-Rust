//! Port of `src/youTubeHostname.js`. There is no JavaScript unit test
//! for this module on its own; the tests below cover the branches of
//! the source function.
//!
//! The caller passes a hostname, not a URL: the links main opens
//! directly and the renderer keeps on its YouTube routes must agree
//! on this check, and both sides extract the hostname first.

/// Whether a URL hostname belongs to YouTube. Case and one trailing
/// dot are ignored, as in the source.
pub fn is_you_tube_hostname(hostname: &str) -> bool {
    let hostname = hostname.to_lowercase();
    let hostname = hostname.strip_suffix('.').unwrap_or(&hostname);
    hostname == "youtu.be"
        || hostname == "youtube.com"
        || hostname.ends_with(".youtube.com")
        || hostname == "youtube-nocookie.com"
        || hostname.ends_with(".youtube-nocookie.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_hosts_and_their_subdomains_match() {
        assert!(is_you_tube_hostname("youtu.be"));
        assert!(is_you_tube_hostname("youtube.com"));
        assert!(is_you_tube_hostname("www.youtube.com"));
        assert!(is_you_tube_hostname("music.youtube.com"));
        assert!(is_you_tube_hostname("a.b.youtube.com"));
        assert!(is_you_tube_hostname("youtube-nocookie.com"));
        assert!(is_you_tube_hostname("www.youtube-nocookie.com"));
    }

    #[test]
    fn case_and_one_trailing_dot_are_ignored() {
        assert!(is_you_tube_hostname("WWW.YouTube.COM"));
        assert!(is_you_tube_hostname("youtube.com."));
        assert!(is_you_tube_hostname("youtu.be."));
        // Only one trailing dot is stripped, as in the source.
        assert!(!is_you_tube_hostname("youtube.com.."));
    }

    #[test]
    fn lookalike_hosts_do_not_match() {
        assert!(!is_you_tube_hostname(""));
        assert!(!is_you_tube_hostname("evil-youtube.com"));
        assert!(!is_you_tube_hostname("notyoutube.com"));
        assert!(!is_you_tube_hostname("youtube.com.evil.example"));
        assert!(!is_you_tube_hostname("youtube-nocookie.com.evil.example"));
        // Subdomains of youtu.be are not in the source's list.
        assert!(!is_you_tube_hostname("www.youtu.be"));
        assert!(!is_you_tube_hostname("youtu.be.evil.example"));
    }
}
