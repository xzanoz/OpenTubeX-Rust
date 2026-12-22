//! Choosing the `/player` response a load plays from, ported
//! from `loadPlayerResponse` inside `loadLocalVideoInfo` in
//! `src/renderer/helpers/api/local.js`. The account acceptance
//! (`local_account_player_response`), the account decision
//! (`local_playback_decisions`), and the direct request
//! (`local_direct_player_request`) are ported elsewhere; which
//! response and token this load ends up with was not.
//!
//! Caller boundary: creating sessions, loading the player
//! script, minting PO tokens, and sending `/player` stay with
//! the caller, which feeds the facts these decisions read and
//! performs the plan they name. No JavaScript unit test covers
//! this choice directly, so the tests follow the source
//! branches.

/// The facts `loadPlayerResponse` reads, as plain values.
/// `should_request_account` is `shouldRequestAccountPlayer` over
/// the page response, and `page_streams_fit_player` its
/// same-named check of the page's script variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerResponseFacts {
    /// The watch page (or direct request) brought a player
    /// response.
    pub has_page_player_response: bool,
    /// A SABR reload context was passed; the direct request
    /// already sent it, the watch page did not.
    pub reload_playback_context: bool,
    /// The response came from the direct `/player` request.
    pub direct: bool,
    /// Usable visionOS streams arrived.
    pub vision_os_streams: bool,
    pub should_request_account: bool,
    pub page_streams_fit_player: bool,
    /// The account request, when made from the page response,
    /// answered with streams.
    pub page_account_answered: bool,
    /// `process.env.IS_NATIVE`.
    pub is_native: bool,
    pub watch_page_ip_blocked: bool,
    /// The caller's `shouldGeneratePoToken()` answer.
    pub should_generate_po_token: bool,
    /// The watch page brought a player response at all, before
    /// the reload-context gate on using it.
    pub has_html_player_response: bool,
}

/// Whether the page's player response can serve as this load's.
/// A reload context the watch page never sent makes its response
/// unusable; the direct request already sent it.
pub fn page_player_response_usable(facts: PlayerResponseFacts) -> bool {
    facts.has_page_player_response && (!facts.reload_playback_context || facts.direct)
}

/// Whether the account is asked from the page response: the
/// watch page already tells whether YouTube asks to sign in,
/// and the account's streams need no token. The direct load
/// never asks here.
pub fn page_tries_account(facts: PlayerResponseFacts) -> bool {
    page_player_response_usable(facts) && !facts.direct && facts.should_request_account
}

/// Whether the player script must be ready before the token
/// queue is occupied. Watch-page metadata with visionOS streams
/// does not need the script unless the user later switches to
/// the WEB legacy formats, so that load skips the wait.
pub fn needs_player_ready(facts: PlayerResponseFacts) -> bool {
    !page_player_response_usable(facts)
        || page_tries_account(facts)
        || (!facts.vision_os_streams && !facts.direct)
}

/// Whether the page response's own streams can play. A page made
/// for another variant of the player script still says whether
/// YouTube asks to sign in, but its streams are requested for
/// this script; visionOS and direct streams do not care.
pub fn page_streams_usable(facts: PlayerResponseFacts) -> bool {
    page_player_response_usable(facts)
        && (facts.vision_os_streams || facts.direct || facts.page_streams_fit_player)
}

/// How the WEB streams' PO token is obtained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoTokenPlan {
    /// The direct request's token, handed to the player as-is.
    DirectToken,
    /// No token: the account's streams need none, or this
    /// platform, a blocked watch page, or the caller says not
    /// to generate one.
    None,
    /// Attest in the background without waiting: the watch
    /// page's metadata and visionOS's streams need no token, so
    /// later videos can skip the watch page, and the WEB legacy
    /// formats mint theirs only when played. A background
    /// failure is only logged, and a second load reuses the
    /// attestation already running.
    BackgroundAttestation,
    /// Mint now and wait; a failure fails the load.
    AwaitToken,
}

/// The token plan, with whether the load also keeps a minter
/// for later (a SABR session outlives later loads in the same
/// tab) and a deferred requester for the WEB legacy formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoTokenDecision {
    pub plan: PoTokenPlan,
    pub keep_minter: bool,
    pub keep_legacy_requester: bool,
}

/// Decide how the PO token is obtained. `page_account_answered`
/// only counts when the account was actually asked from the
/// page; the caller reports the answer it got.
pub fn po_token_decision(facts: PlayerResponseFacts) -> PoTokenDecision {
    if facts.direct {
        return PoTokenDecision {
            plan: PoTokenPlan::DirectToken,
            keep_minter: false,
            keep_legacy_requester: false,
        };
    }
    let page_account = page_tries_account(facts) && facts.page_account_answered;
    if page_account
        || !facts.is_native
        || facts.watch_page_ip_blocked
        || !facts.should_generate_po_token
    {
        return PoTokenDecision {
            plan: PoTokenPlan::None,
            keep_minter: false,
            keep_legacy_requester: false,
        };
    }
    if facts.vision_os_streams && facts.has_html_player_response {
        PoTokenDecision {
            plan: PoTokenPlan::BackgroundAttestation,
            keep_minter: true,
            keep_legacy_requester: true,
        }
    } else {
        PoTokenDecision {
            plan: PoTokenPlan::AwaitToken,
            keep_minter: true,
            keep_legacy_requester: false,
        }
    }
}

/// Where the load's player response comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerResponseSource {
    /// The page response itself; the account's streams, when
    /// they answered, replace it afterwards.
    Page,
    /// A fresh `/player` request, carrying the reload context
    /// when one was passed.
    ExecutePlayer,
}

/// Decide the response source: the page's when its streams are
/// usable or the account already answered from it.
pub fn player_response_source(facts: PlayerResponseFacts) -> PlayerResponseSource {
    let page_account = page_tries_account(facts) && facts.page_account_answered;
    if page_streams_usable(facts) || page_account {
        PlayerResponseSource::Page
    } else {
        PlayerResponseSource::ExecutePlayer
    }
}

/// The fixed fields of the executed `/player` request, beside
/// the video ID, the signature timestamp, and the PO token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExecutePlayerFields {
    pub racy_check_ok: bool,
    pub content_check_ok: bool,
    pub vis: u32,
    pub splay: bool,
    pub lact_milliseconds: &'static str,
}

/// The executed request's fixed fields.
pub const EXECUTE_PLAYER_FIELDS: ExecutePlayerFields = ExecutePlayerFields {
    racy_check_ok: true,
    content_check_ok: true,
    vis: 0,
    splay: false,
    lact_milliseconds: "-1",
};

/// How the signed-in account figures in this load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountAttempt {
    /// Already settled from the page response, answered or not:
    /// no second attempt follows the executed request, even
    /// when the page's streams did not fit the player script.
    FromPage { tried: bool, answered: bool },
    /// Decided from the executed response's playability, which
    /// the caller judges with `shouldRequestAccountPlayer`.
    FromExecutedResponse,
}

/// Decide where the account attempt is settled.
pub fn account_attempt(facts: PlayerResponseFacts) -> AccountAttempt {
    if page_player_response_usable(facts) && !facts.direct {
        AccountAttempt::FromPage {
            tried: page_tries_account(facts),
            answered: page_tries_account(facts) && facts.page_account_answered,
        }
    } else {
        AccountAttempt::FromExecutedResponse
    }
}

/// The microformat the account's response plays with: its own,
/// or the WEB response's when the account's lacks one, since
/// the WEB response can still have the details the account's
/// lacks. The preroll clock also restarts when the account
/// answers, as its preroll holds its streams back from then.
pub fn account_microformat<T>(account: Option<T>, web: Option<T>) -> Option<T> {
    account.or(web)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page_load() -> PlayerResponseFacts {
        PlayerResponseFacts {
            has_page_player_response: true,
            reload_playback_context: false,
            direct: false,
            vision_os_streams: false,
            should_request_account: false,
            page_streams_fit_player: true,
            page_account_answered: false,
            is_native: true,
            watch_page_ip_blocked: false,
            should_generate_po_token: true,
            has_html_player_response: true,
        }
    }

    #[test]
    fn a_reload_context_discards_the_watch_page_response_but_not_the_direct_one() {
        let reload = PlayerResponseFacts {
            reload_playback_context: true,
            ..page_load()
        };
        assert!(!page_player_response_usable(reload));
        assert!(page_player_response_usable(PlayerResponseFacts {
            direct: true,
            ..reload
        }));
        assert!(!page_player_response_usable(PlayerResponseFacts {
            has_page_player_response: false,
            ..page_load()
        }));
    }

    #[test]
    fn the_player_script_wait_is_skipped_only_for_vision_os_metadata() {
        // VisionOS streams plus page metadata: no wait.
        assert!(!needs_player_ready(PlayerResponseFacts {
            vision_os_streams: true,
            ..page_load()
        }));
        // Without visionOS the script deciphers the WEB streams.
        assert!(needs_player_ready(page_load()));
        // Asking the account needs the signature timestamp.
        assert!(needs_player_ready(PlayerResponseFacts {
            vision_os_streams: true,
            should_request_account: true,
            ..page_load()
        }));
        // No page response at all always waits, visionOS or not.
        assert!(needs_player_ready(PlayerResponseFacts {
            has_page_player_response: false,
            has_html_player_response: false,
            vision_os_streams: true,
            ..page_load()
        }));
        // The direct load brought its own script.
        assert!(!needs_player_ready(PlayerResponseFacts {
            direct: true,
            ..page_load()
        }));
    }

    #[test]
    fn page_streams_need_a_fitting_script_unless_other_streams_play() {
        let unfit = PlayerResponseFacts {
            page_streams_fit_player: false,
            ..page_load()
        };
        assert!(!page_streams_usable(unfit));
        assert_eq!(
            player_response_source(unfit),
            PlayerResponseSource::ExecutePlayer
        );
        for facts in [
            PlayerResponseFacts {
                vision_os_streams: true,
                ..unfit
            },
            PlayerResponseFacts {
                direct: true,
                ..unfit
            },
            page_load(),
        ] {
            assert!(page_streams_usable(facts));
            assert_eq!(player_response_source(facts), PlayerResponseSource::Page);
        }
    }

    #[test]
    fn an_answered_account_keeps_the_page_response_even_when_unfit() {
        let facts = PlayerResponseFacts {
            page_streams_fit_player: false,
            should_request_account: true,
            page_account_answered: true,
            ..page_load()
        };
        assert_eq!(player_response_source(facts), PlayerResponseSource::Page);
        assert_eq!(
            account_attempt(facts),
            AccountAttempt::FromPage {
                tried: true,
                answered: true
            }
        );
    }

    #[test]
    fn the_account_is_not_asked_twice() {
        // Asked from the page and refused: the executed response
        // does not trigger a second attempt.
        let facts = PlayerResponseFacts {
            page_streams_fit_player: false,
            should_request_account: true,
            page_account_answered: false,
            ..page_load()
        };
        assert_eq!(
            account_attempt(facts),
            AccountAttempt::FromPage {
                tried: true,
                answered: false
            }
        );
        // Never asked from the page either: still settled there.
        assert_eq!(
            account_attempt(page_load()),
            AccountAttempt::FromPage {
                tried: false,
                answered: false
            }
        );
        // No usable page response: the executed one decides.
        for facts in [
            PlayerResponseFacts {
                has_page_player_response: false,
                has_html_player_response: false,
                ..page_load()
            },
            PlayerResponseFacts {
                direct: true,
                ..page_load()
            },
            PlayerResponseFacts {
                reload_playback_context: true,
                ..page_load()
            },
        ] {
            assert_eq!(account_attempt(facts), AccountAttempt::FromExecutedResponse);
        }
    }

    #[test]
    fn token_plans_follow_the_load_kind() {
        assert_eq!(
            po_token_decision(PlayerResponseFacts {
                direct: true,
                ..page_load()
            }),
            PoTokenDecision {
                plan: PoTokenPlan::DirectToken,
                keep_minter: false,
                keep_legacy_requester: false
            }
        );
        // VisionOS streams with page metadata attest behind
        // playback and keep both later minters.
        assert_eq!(
            po_token_decision(PlayerResponseFacts {
                vision_os_streams: true,
                ..page_load()
            }),
            PoTokenDecision {
                plan: PoTokenPlan::BackgroundAttestation,
                keep_minter: true,
                keep_legacy_requester: true
            }
        );
        // VisionOS without a page response still waits: the
        // executed response's streams are the WEB ones.
        assert_eq!(
            po_token_decision(PlayerResponseFacts {
                vision_os_streams: true,
                has_page_player_response: false,
                has_html_player_response: false,
                ..page_load()
            })
            .plan,
            PoTokenPlan::AwaitToken
        );
        assert_eq!(
            po_token_decision(page_load()),
            PoTokenDecision {
                plan: PoTokenPlan::AwaitToken,
                keep_minter: true,
                keep_legacy_requester: false
            }
        );
    }

    #[test]
    fn no_token_when_the_account_answered_or_generation_is_off() {
        for facts in [
            PlayerResponseFacts {
                should_request_account: true,
                page_account_answered: true,
                ..page_load()
            },
            PlayerResponseFacts {
                is_native: false,
                ..page_load()
            },
            PlayerResponseFacts {
                watch_page_ip_blocked: true,
                ..page_load()
            },
            PlayerResponseFacts {
                should_generate_po_token: false,
                ..page_load()
            },
        ] {
            assert_eq!(po_token_decision(facts).plan, PoTokenPlan::None);
        }
        // An account answer that was never asked for does not
        // suppress the token.
        assert_eq!(
            po_token_decision(PlayerResponseFacts {
                page_account_answered: true,
                ..page_load()
            })
            .plan,
            PoTokenPlan::AwaitToken
        );
    }

    #[test]
    fn the_account_microformat_falls_back_to_the_web_one() {
        assert_eq!(
            account_microformat(Some("account"), Some("web")),
            Some("account")
        );
        assert_eq!(account_microformat(None, Some("web")), Some("web"));
        assert_eq!(account_microformat::<&str>(None, None), None);
        assert_eq!(EXECUTE_PLAYER_FIELDS.lact_milliseconds, "-1");
        assert_eq!(EXECUTE_PLAYER_FIELDS.vis, 0);
    }
}
