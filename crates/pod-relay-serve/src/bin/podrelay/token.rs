//! `podrelay mint`: one token of a scope, from the first secret of a secret
//! file. The file must be private, as the file of `--forward-secret`.

use std::path::Path;

use pod_core::{Class, Failure, Stage};
use pod_relay_core::token::{self, LIFE_MAX_MS, Scope};
use pod_relay_serve::ssh::TOKEN_LIFE_MS;

use super::args::read_secrets;

/// The words of `--scope`, as a refusal names them.
fn scopes() -> String {
    Scope::ALL.map(Scope::name).join(", ")
}

fn usage(why: String) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why)
}

/// The default life of a token in seconds: the life of the token that
/// `/v1/mint` gives.
pub const LIFE_DEFAULT: u64 = TOKEN_LIFE_MS / 1000;

/// The token of `scope` that lives `life` seconds from `now_ms`, from the
/// first secret of `file`.
pub fn mint(scope: &str, file: &Path, life: u64, now_ms: u64) -> Result<String, Failure> {
    let scope = Scope::parse(scope).ok_or_else(|| usage(format!("--scope {scope:?}: the scopes are {}", scopes())))?;
    if life == 0 || life > LIFE_MAX_MS / 1000 {
        return Err(usage(format!("--life {life}: give 1 to {} seconds", LIFE_MAX_MS / 1000)));
    }
    let secrets = read_secrets(file).map_err(|why| Failure::new(Stage::Host, Class::Config, why))?;
    let first = secrets.first().ok_or_else(|| Failure::new(Stage::Host, Class::Config, "no secret".to_string()))?;
    token::mint(first, scope, now_ms, life * 1000).map_err(|e| usage(e.to_string()))
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    /// A made-up secret in a file of the mode `mode`.
    fn file(name: &str, mode: u32) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("podrelay-token-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secret");
        let text = format!("{}\n{}\n", "a".repeat(40), "b".repeat(40));
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    #[test]
    fn the_token_verifies_against_its_scope_and_the_first_secret() {
        let path = file("verify", 0o600);
        let first = token::Secret::new("a".repeat(40).as_bytes()).unwrap();
        let second = token::Secret::new("b".repeat(40).as_bytes()).unwrap();
        for scope in Scope::ALL {
            let text = mint(scope.name(), &path, 600, NOW).unwrap();
            let ok = token::verify(std::slice::from_ref(&first), scope, &text, NOW).unwrap();
            assert_eq!((ok.scope, ok.exp_ms), (scope, NOW + 600_000));
            assert!(token::verify(std::slice::from_ref(&second), scope, &text, NOW).is_err(), "the first secret");
        }
        let forward = mint("forward", &path, LIFE_DEFAULT, NOW).unwrap();
        let other = token::verify(&[first], Scope::Iroh, &forward, NOW);
        assert_eq!(other.unwrap_err(), token::Refusal::OtherScope, "a wrong scope refuses");
    }

    #[test]
    fn a_scope_that_is_not_one_and_a_life_out_of_range_are_usage_errors() {
        let path = file("usage", 0o600);
        for (scope, life, why) in
            [("ssh", 60, "the scopes are forward, iroh"), ("iroh", 0, "--life 0"), ("iroh", 259_201, "--life")]
        {
            let failed = mint(scope, &path, life, NOW).unwrap_err();
            assert!(failed.class == Class::Usage && failed.to_string().contains(why), "{scope} {life}: {failed}");
        }
    }

    #[test]
    fn a_secret_file_that_others_can_read_is_refused_and_not_shown() {
        for mode in [0o644, 0o640, 0o604] {
            let path = file(&format!("open{mode:o}"), mode);
            let failed = mint("forward", &path, 60, NOW).unwrap_err();
            assert_eq!(failed.class, Class::Config, "{failed}");
            assert!(!failed.to_string().contains(&"a".repeat(8)), "{failed}");
        }
        let failed = mint("forward", Path::new("/nonexistent/podrelay-secret"), 60, NOW).unwrap_err();
        assert_eq!(failed.class, Class::Config, "{failed}");
    }
}
