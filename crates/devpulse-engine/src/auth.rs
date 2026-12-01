//! Shared-secret authentication for local event submissions and UI connections.
//!
//! Binding to `127.0.0.1` keeps other machines out, but any local process (or a web page in a
//! browser) can reach a loopback port. Every request except the health check must therefore
//! present the per-install token, which only processes running as the same user can read from
//! the service file (see [`crate::service_file`]).

use std::fmt;

/// Number of random bytes in a token (256 bits).
const TOKEN_BYTES: usize = 32;
/// Length of the hex-encoded token.
pub const TOKEN_HEX_LEN: usize = TOKEN_BYTES * 2;

/// A secret bearer token. Its `Debug` output is redacted so it never reaches logs.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthToken(String);

#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error("the operating system random number generator failed: {0}")]
    Random(getrandom::Error),
    #[error("a token must be {TOKEN_HEX_LEN} lowercase hexadecimal characters")]
    Malformed,
}

impl AuthToken {
    /// Generates a new token from the operating system's secure random number generator.
    ///
    /// # Errors
    ///
    /// Returns [`TokenError::Random`] if the OS random number generator is unavailable.
    pub fn generate() -> Result<Self, TokenError> {
        let mut bytes = [0_u8; TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(TokenError::Random)?;
        let mut hex = String::with_capacity(TOKEN_HEX_LEN);
        for byte in bytes {
            hex.push(hex_digit(byte >> 4));
            hex.push(hex_digit(byte & 0x0f));
        }
        Ok(Self(hex))
    }

    /// Parses a token previously produced by [`AuthToken::generate`].
    ///
    /// # Errors
    ///
    /// Returns [`TokenError::Malformed`] unless `value` is exactly [`TOKEN_HEX_LEN`] lowercase
    /// hexadecimal characters.
    pub fn parse(value: &str) -> Result<Self, TokenError> {
        let valid = value.len() == TOKEN_HEX_LEN
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(TokenError::Malformed)
        }
    }

    /// The token text, for writing to the service file.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Compares `candidate` with this token in constant time with respect to its content, so
    /// response timing does not reveal how many leading characters matched.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> bool {
        let expected = self.0.as_bytes();
        let candidate = candidate.as_bytes();
        // The length is public (fixed by the format), so an early return leaks nothing.
        if expected.len() != candidate.len() {
            return false;
        }
        let difference = expected
            .iter()
            .zip(candidate)
            .fold(0_u8, |acc, (a, b)| acc | (a ^ b));
        // `black_box` stops the optimizer from turning the fold into an early-exit comparison.
        std::hint::black_box(difference) == 0
    }
}

impl fmt::Debug for AuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthToken(<redacted>)")
    }
}

fn hex_digit(nibble: u8) -> char {
    char::from(b"0123456789abcdef"[usize::from(nibble & 0x0f)])
}

/// Extracts the token from an `Authorization: Bearer <token>` header value.
pub(crate) fn bearer_token(header: &str) -> Option<&str> {
    let (scheme, token) = header.trim().split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_unique_and_parseable() {
        let a = AuthToken::generate().expect("token");
        let b = AuthToken::generate().expect("token");
        assert_ne!(a, b);
        assert_eq!(a.expose().len(), TOKEN_HEX_LEN);
        assert_eq!(AuthToken::parse(a.expose()).expect("parse"), a);
    }

    #[test]
    fn rejects_malformed_tokens() {
        for value in [
            "",
            "abc",
            &"A".repeat(TOKEN_HEX_LEN),
            &"g".repeat(TOKEN_HEX_LEN),
        ] {
            assert!(AuthToken::parse(value).is_err(), "{value:?}");
        }
    }

    #[test]
    fn verify_requires_an_exact_match() {
        let token = AuthToken::generate().expect("token");
        assert!(token.verify(token.expose()));
        assert!(!token.verify(""));
        assert!(!token.verify(&token.expose()[1..]));
        let mut flipped = token.expose().to_owned();
        let last = if flipped.ends_with('0') { "1" } else { "0" };
        flipped.replace_range(TOKEN_HEX_LEN - 1.., last);
        assert!(!token.verify(&flipped));
    }

    #[test]
    fn debug_output_is_redacted() {
        let token = AuthToken::generate().expect("token");
        assert!(!format!("{token:?}").contains(token.expose()));
    }

    #[test]
    fn parses_bearer_headers() {
        assert_eq!(bearer_token("Bearer abc"), Some("abc"));
        assert_eq!(bearer_token("bearer   abc "), Some("abc"));
        assert_eq!(bearer_token("Basic abc"), None);
        assert_eq!(bearer_token("Bearer"), None);
    }
}
