//! The part of a tunnel token that is wrong.

use std::fmt;

/// Why `parse_token` refuses a token. Each text names one part and holds no
/// byte of the token, so a caller can print it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenError {
    /// The token is not base64.
    NotBase64,
    /// The token decodes, but the bytes are not a JSON object.
    NotJson,
    /// The field `a`, `t` or `s` is absent or is not a string.
    MissingField(&'static str),
    /// The field `s` is not base64.
    SecretNotBase64,
    /// The field `t` is not a UUID.
    TunnelIdNotUuid,
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenError::NotBase64 => f.write_str("the token is not base64"),
            TokenError::NotJson => f.write_str("the token is base64, but its content is not JSON"),
            TokenError::MissingField(name) => write!(f, "the token has no string field {name:?}"),
            TokenError::SecretNotBase64 => f.write_str("the field \"s\" of the token is not base64"),
            TokenError::TunnelIdNotUuid => f.write_str("the field \"t\" of the token is not a UUID"),
        }
    }
}

impl std::error::Error for TokenError {}

#[cfg(test)]
mod tests {
    use super::TokenError;
    use crate::config::parse_token;
    use crate::fail::find;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use pod_core::Class;

    const ID: &str = "9f1c2d3e-1bff-456b-8c2c-75a014cdc4c8";
    const SECRET: &str = "c2VjcmV0LWJ5dGVzLWRvLW5vdC1wcmludA==";

    fn token(json: &str) -> String {
        STANDARD.encode(json)
    }

    fn kind(token: &str) -> TokenError {
        let failure = parse_token(token).unwrap_err();
        assert_eq!(failure.class, Class::Config);
        *find::<TokenError>(&failure).expect("a TokenError in the chain")
    }

    #[test]
    fn parse_token_names_each_bad_part() {
        assert_eq!(kind("!!not base64!!"), TokenError::NotBase64);
        assert_eq!(kind(&token("not json")), TokenError::NotJson);
        assert_eq!(kind(&token("[1]")), TokenError::MissingField("a"));
        assert_eq!(kind(&token(&format!(r#"{{"t":"{ID}","s":"{SECRET}"}}"#))), TokenError::MissingField("a"));
        assert_eq!(kind(&token(&format!(r#"{{"a":"x","s":"{SECRET}"}}"#))), TokenError::MissingField("t"));
        assert_eq!(kind(&token(&format!(r#"{{"a":"x","t":"{ID}"}}"#))), TokenError::MissingField("s"));
        assert_eq!(kind(&token(&format!(r#"{{"a":"x","t":"{ID}","s":5}}"#))), TokenError::MissingField("s"));
        assert_eq!(kind(&token(&format!(r#"{{"a":"x","t":"{ID}","s":"%%%"}}"#))), TokenError::SecretNotBase64);
        assert_eq!(kind(&token(&format!(r#"{{"a":"x","t":"nope","s":"{SECRET}"}}"#))), TokenError::TunnelIdNotUuid);
    }

    #[test]
    fn parse_token_accepts_a_good_token() {
        assert!(parse_token(&token(&format!(r#"{{"a":"x","t":"{ID}","s":"{SECRET}"}}"#))).is_ok());
    }

    #[test]
    fn parse_token_errors_hold_no_part_of_the_token() {
        let marker = "SuperSecretMarker";
        let bad = [
            format!("{marker}!!"),
            token(&format!("{marker} not json")),
            token(&format!(r#"{{"a":"x","t":"{ID}","s":{{"{marker}":1}}}}"#)),
            token(&format!(r#"{{"a":"x","t":"{ID}","s":"{marker}%%"}}"#)),
            token(&format!(r#"{{"a":"x","t":"{marker}","s":"{SECRET}"}}"#)),
            token(&format!(r#"{{"a":"{marker}","t":"{ID}"}}"#)),
        ];
        for text in bad {
            let failure = parse_token(&text).unwrap_err();
            let shown = format!("{failure} | {} | {failure:?}", failure.chain());
            assert!(!shown.contains(marker) && !shown.contains(SECRET), "{shown}");
            assert!(!shown.contains(&text), "{shown}");
        }
    }
}
