//! The rule of a name: of a net, a member, a tag, a role or a deployment.

/// The longest name.
pub const NAME_MOST: usize = 63;

/// Whether `name` can name a net, a tag or a role, or a member in a
/// document read: letters, digits, `-` and `_`, 63 at most, not first `-`;
/// never a dot, so that no DNS name is one. The refusal says its cause.
pub fn check_name(name: &str) -> Result<(), String> {
    let cause = if name.is_empty() {
        "it is empty".to_string()
    } else if name.len() > NAME_MOST && name.is_ascii() {
        // A longer name beyond ASCII is said by its first such character.
        format!("it has {} characters, {NAME_MOST} at most", name.len())
    } else if name.starts_with('-') {
        "it begins with '-'".to_string()
    } else if let Some(bad) = name.chars().find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))) {
        format!("{bad:?} is not allowed: letters, digits, '-' and '_' alone, and no dot")
    } else {
        return Ok(());
    };
    Err(format!("{} is not a name: {cause}", shown(name)))
}

/// A name as a refusal shows it: quoted, cut after 32 characters when it is
/// longer than a name can be.
fn shown(name: &str) -> String {
    match name.len() > NAME_MOST {
        true => format!("{:?}...", name.chars().take(32).collect::<String>()),
        false => format!("{name:?}"),
    }
}
