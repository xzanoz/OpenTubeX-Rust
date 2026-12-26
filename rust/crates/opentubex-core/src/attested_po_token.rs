//! Attested PO tokens, ported from `src/main/attestedPoToken.js`.
//!
//! BotGuard returns a longer token when it doesn't trust the attestation.
//! YouTube serves such a session about a minute of media, then withholds
//! the rest pending attestation. Another BotGuard run usually returns an
//! attested token. Minting itself stays with the caller; a failed first
//! mint propagates, as the rejected promise does in JavaScript.

const MAX_ATTESTED_PO_TOKEN_LENGTH: usize = 120;
const MAX_ATTEMPTS: usize = 3;

/// Whether a token is short enough to be attested. Length is counted in
/// UTF-16 code units, as JavaScript's `token.length` counts.
pub fn is_attested_po_token(token: &str) -> bool {
    // Empty/blank is no token at all, however short: treating
    // it as attested would stop the retry loop on nothing.
    !token.trim().is_empty() && token.encode_utf16().count() <= MAX_ATTESTED_PO_TOKEN_LENGTH
}

/// Mints a token, minting again while it is pending attestation, up to
/// three attempts in all. A failed retry keeps the token pending
/// attestation, since playback can still recover from such a session.
pub fn mint_attested_po_token<E>(mut mint: impl FnMut() -> Result<String, E>) -> Result<String, E> {
    let mut token = mint()?;
    for _ in 1..MAX_ATTEMPTS {
        if is_attested_po_token(&token) {
            break;
        }
        match mint() {
            Ok(next) => token = next,
            Err(_) => break,
        }
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attested() -> String {
        "a".repeat(120)
    }

    fn pending() -> String {
        "p".repeat(124)
    }

    #[test]
    fn an_attested_token_is_minted_once() {
        let mut mints = 0;
        let token = mint_attested_po_token(|| {
            mints += 1;
            Ok::<_, String>(attested())
        })
        .unwrap();
        assert_eq!(token, attested());
        assert_eq!(mints, 1);
    }

    #[test]
    fn an_empty_token_is_not_attested() {
        assert!(!is_attested_po_token(""));
        assert!(!is_attested_po_token("  "));
        let mut tokens = vec![String::new(), attested()].into_iter();
        let token = mint_attested_po_token(|| Ok::<_, String>(tokens.next().unwrap())).unwrap();
        assert_eq!(token, attested());
    }

    #[test]
    fn a_longer_token_pending_attestation_is_minted_again() {
        let mut tokens = vec![pending(), pending(), attested()].into_iter();
        let token = mint_attested_po_token(|| Ok::<_, String>(tokens.next().unwrap())).unwrap();
        assert_eq!(token, attested());
        assert_eq!(tokens.len(), 0);
    }

    #[test]
    fn a_failed_retry_keeps_the_token_pending_attestation() {
        let mut mints = 0;
        let token = mint_attested_po_token(|| {
            mints += 1;
            if mints > 1 {
                Err("timed out".to_string())
            } else {
                Ok(pending())
            }
        })
        .unwrap();
        assert_eq!(token, pending());
        assert_eq!(mints, 2);
    }

    #[test]
    fn the_last_token_is_used_once_the_attempts_run_out() {
        let mut mints = 0;
        let token = mint_attested_po_token(|| {
            mints += 1;
            Ok::<_, String>(format!("{mints:<124}", mints = mints).replace(' ', "p"))
        })
        .unwrap();
        assert_eq!(token, format!("3{}", "p".repeat(123)));
        assert_eq!(mints, 3);
    }

    #[test]
    fn a_failed_first_mint_propagates() {
        let result = mint_attested_po_token(|| Err::<String, _>("no BotGuard".to_string()));
        assert_eq!(result, Err("no BotGuard".to_string()));
    }
}
