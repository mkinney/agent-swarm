//! Remote control of a tool under `coor wrap --headless` (NeoTech/agent-swarm#678): the option of the tool profile and the name of the session; the option of Claude Code (`--remote-control [name]`) is from its public command help.

use super::screen::Profile;

/// `remote_control` of `[wrap]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RemoteControl {
    /// On, with the agent id as the name (the default).
    #[default]
    On,
    Off,
    /// On, with this name.
    Named(String),
}

impl RemoteControl {
    /// Read the key: `true`, `false` or a name. A name that starts with `-`
    /// would be an option of the tool.
    pub fn from_value(value: &toml::Value) -> Result<RemoteControl, String> {
        match value {
            toml::Value::Boolean(true) => Ok(RemoteControl::On),
            toml::Value::Boolean(false) => Ok(RemoteControl::Off),
            toml::Value::String(name)
                if !name.trim().is_empty()
                    && !name.starts_with('-')
                    && !name.chars().any(char::is_control) =>
            {
                Ok(RemoteControl::Named(name.clone()))
            }
            _ => Err(
                "'remote_control' must be true, false or a name that does not start with '-'"
                    .into(),
            ),
        }
    }
}

/// The words that coor adds to the program, and the log line that says what
/// coor did.
pub fn words(
    setting: &RemoteControl,
    profile: Option<&Profile>,
    tool: &str,
    program: &[String],
    agent_id: &str,
) -> (Vec<String>, String) {
    let without = |why: String| (Vec::new(), format!("coor wrap: remote control: {why}"));
    let name = match setting {
        RemoteControl::Off => return without("off".into()),
        RemoteControl::On => agent_id,
        RemoteControl::Named(name) => name,
    };
    let Some(option) = profile.and_then(|p| p.remote_control.as_deref()) else {
        return without(format!(
            "coor knows no option of '{tool}' for it: the tool starts without it"
        ));
    };
    let given = |word: &String| {
        word.strip_prefix(option)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
    };
    if program.iter().any(given) {
        return without(format!(
            "the program words have {option}: coor adds nothing"
        ));
    }
    // After a bare `--`, the tool reads the added words as text.
    if program.iter().any(|word| word == "--") {
        return without("the program words have a '--': the tool starts without it".into());
    }
    (
        vec![option.to_string(), name.to_string()],
        format!(
            "coor wrap: remote control: on with {option} {name} (a start script must pass its \
             arguments to {tool})"
        ),
    )
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
