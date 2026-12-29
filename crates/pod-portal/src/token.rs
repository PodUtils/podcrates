//! The token of a request: the header that carries it, what its digest
//! covers, and the compare. The server keeps the SHA-256 alone: the token of
//! a file or of a variable is not kept.

use pod_core::entropy::same_secret;
use pod_core::http1::{Request, is_tchar};
use sha2::{Digest as _, Sha256};

/// The header whose value has the form `Bearer TOKEN`.
const AUTHORIZATION: &str = "authorization";

/// The shortest token that a start takes.
const LEAST: usize = 16;

/// What the digest of a token covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// The text of the header, as it was sent.
    #[default]
    Text,
    /// The 32 bytes that the 64 hex digits of the header give.
    Hex,
}

/// The check of the token of a request.
#[derive(Clone)]
pub struct Token {
    /// In lower case, as the names of a request are.
    header: String,
    form: Form,
    digest: [u8; 32],
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Token(in {})", self.header)
    }
}

/// The 32 bytes of 64 hex digits, in any case.
pub(crate) fn bytes_of(text: &str) -> Option<[u8; 32]> {
    let digits: Vec<u8> = text.chars().map_while(|c| c.to_digit(16)).map(|d| d as u8).collect();
    if text.len() != 64 || digits.len() != 64 {
        return None;
    }
    Some(std::array::from_fn(|n| (digits[2 * n] << 4) | digits[2 * n + 1]))
}

fn digest_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

impl Token {
    /// The check of the token `token`, which a request carries in `header`.
    /// No error holds a part of the token.
    pub fn new(header: &str, form: Form, token: &str) -> Result<Token, String> {
        let digest = match form {
            Form::Text if token.len() < LEAST => return Err(format!("the token has fewer than {LEAST} characters")),
            Form::Text if !token.bytes().all(|b| b.is_ascii_graphic()) => {
                return Err("the token has a space or a character that is not ASCII".to_string());
            }
            Form::Text => digest_of(token.as_bytes()),
            Form::Hex => digest_of(&bytes_of(token).ok_or("the token is not 64 hex digits")?),
        };
        Token::with(header, form, digest)
    }

    /// The check of a token whose SHA-256 has the 64 hex digits `digest`.
    pub fn of_digest(header: &str, form: Form, digest: &str) -> Result<Token, String> {
        Token::with(header, form, bytes_of(digest).ok_or("the digest of the token is not 64 hex digits")?)
    }

    /// The SHA-256 of the token, in the 64 hex digits that [`Token::of_digest`]
    /// takes.
    pub fn digest_hex(&self) -> String {
        self.digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Its parts, for [`crate::Settings::entry_digest`].
    pub(crate) fn parts(&self) -> [&[u8]; 3] {
        let form: &[u8] = match self.form {
            Form::Text => b"text",
            Form::Hex => b"hex",
        };
        [self.header.as_bytes(), form, &self.digest]
    }

    fn with(header: &str, form: Form, digest: [u8; 32]) -> Result<Token, String> {
        check_header(header)?;
        Ok(Token { header: header.to_ascii_lowercase(), form, digest })
    }

    /// Whether `head` carries the token, one time. The digests are compared
    /// in constant time.
    pub fn opens(&self, head: &Request) -> bool {
        let Some(sent) = sole(head, &self.header) else { return false };
        let sent = if self.header == AUTHORIZATION {
            match sent.split_once(' ') {
                Some((scheme, token)) if scheme.eq_ignore_ascii_case("bearer") => token.trim_start_matches(' '),
                _ => return false,
            }
        } else {
            sent
        };
        let given = match self.form {
            Form::Text => digest_of(sent.as_bytes()),
            Form::Hex => match bytes_of(sent) {
                Some(bytes) => digest_of(&bytes),
                None => return false,
            },
        };
        same_secret(&self.digest, &given)
    }
}

/// A name of a header is a token of HTTP.
pub(crate) fn check_header(name: &str) -> Result<(), String> {
    match !name.is_empty() && name.bytes().all(is_tchar) {
        true => Ok(()),
        false => Err(format!("{name:?} is not the name of a header")),
    }
}

/// The value of the header `name`, in lower case, when the request has it
/// one time.
pub(crate) fn sole<'a>(head: &'a Request, name: &str) -> Option<&'a str> {
    let mut values = head.headers.iter().filter(|(n, _)| n == name).map(|(_, value)| value.as_str());
    match (values.next(), values.next()) {
        (Some(value), None) => Some(value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "a-made-up-token-of-a-test";

    fn head(fields: &str) -> Request {
        pod_core::http1::parse_request(format!("GET /ws HTTP/1.1\r\nHost: h\r\n{fields}\r\n").as_bytes()).unwrap()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn authorization_carries_a_bearer_and_another_header_the_text() {
        let token = Token::new("Authorization", Form::Text, TEXT).unwrap();
        for good in [format!("Authorization: Bearer {TEXT}\r\n"), format!("authorization: bearer  {TEXT}\r\n")] {
            assert!(token.opens(&head(&good)), "{good}");
        }
        for bad in [
            String::new(),
            format!("Authorization: {TEXT}\r\n"),
            format!("Authorization: Basic {TEXT}\r\n"),
            format!("Authorization: Bearer {TEXT}x\r\n"),
            "Authorization: Bearer\r\n".to_string(),
            format!("X-Lease: {TEXT}\r\n"),
            format!("Authorization: Bearer {TEXT}\r\nAuthorization: Bearer {TEXT}\r\n"),
        ] {
            assert!(!token.opens(&head(&bad)), "{bad}");
        }
        let token = Token::new("X-Lease", Form::Text, TEXT).unwrap();
        assert!(token.opens(&head(&format!("x-lease: {TEXT}\r\n"))));
        assert!(!token.opens(&head(&format!("X-Lease: Bearer {TEXT}\r\n"))));
    }

    /// The two forms of a digest: of the text of the header, and of the 32
    /// bytes that its hex digits give.
    #[test]
    fn the_form_says_what_the_digest_covers() {
        let bytes: [u8; 32] = std::array::from_fn(|n| n as u8 * 7);
        let sent = hex(&bytes);
        let of_text = Token::of_digest("X-Lease", Form::Text, &hex(&digest_of(sent.as_bytes()))).unwrap();
        let of_bytes = Token::of_digest("X-Lease", Form::Hex, &hex(&digest_of(&bytes))).unwrap();
        let (lower, upper) =
            (head(&format!("X-Lease: {sent}\r\n")), head(&format!("X-Lease: {}\r\n", sent.to_uppercase())));
        assert!(of_text.opens(&lower) && of_bytes.opens(&lower));
        assert!(!of_text.opens(&upper), "the text is compared as it was sent");
        assert!(of_bytes.opens(&upper), "the bytes are the same");
        assert!(Token::new("X-Lease", Form::Hex, &sent).unwrap().opens(&lower));
        for bad in [&sent[1..], &format!("{sent}00"), &format!("+{}", &sent[1..]), &format!("{}é", &sent[2..])] {
            assert!(!of_bytes.opens(&head(&format!("X-Lease: {bad}\r\n"))), "{bad}");
        }
    }

    #[test]
    fn a_start_refuses_a_bad_token_and_no_error_holds_it() {
        for (form, bad) in [(Form::Text, "short-one"), (Form::Text, "a made-up token of a test"), (Form::Hex, TEXT)] {
            let why = Token::new("X-Lease", form, bad).unwrap_err();
            assert!(!why.contains(bad), "{why}");
        }
        assert!(Token::of_digest("X-Lease", Form::Text, TEXT).is_err());
        assert!(Token::new("X Lease", Form::Text, TEXT).is_err());
        assert_eq!(format!("{:?}", Token::new("X-Lease", Form::Text, TEXT).unwrap()), "Token(in x-lease)");
    }
}
