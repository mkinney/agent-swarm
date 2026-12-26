//! Tests of the remote control of a headless tool (remote.rs, NeoTech/agent-swarm#678).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;

fn call(setting: &RemoteControl, tool: &str, program: &[&str]) -> (Vec<String>, String) {
    let program: Vec<String> = program.iter().map(|w| w.to_string()).collect();
    let profile = Profile::built_in(tool);
    words(setting, profile.as_ref(), tool, &program, "me-1")
}

#[test]
fn claude_gets_the_agent_id_or_the_name_of_the_setting() {
    let (words, line) = call(&RemoteControl::On, "claude", &["claude"]);
    assert_eq!(words, ["--remote-control", "me-1"]);
    assert!(line.contains("on with --remote-control me-1"), "{line}");
    let named = RemoteControl::Named("Build box".into());
    let (words, _) = call(&named, "claude", &["claude"]);
    assert_eq!(words, ["--remote-control", "Build box"]);
}

#[test]
fn nothing_is_added_and_one_line_says_why() {
    for (setting, tool, program, why) in [
        (RemoteControl::Off, "claude", vec!["claude"], "off"),
        (RemoteControl::On, "codex", vec!["codex"], "no option"),
        (RemoteControl::On, "grok", vec!["grok"], "no option"),
        (
            RemoteControl::On,
            "claude",
            vec!["claude", "--remote-control=mine"],
            "coor adds nothing",
        ),
        (
            RemoteControl::On,
            "claude",
            vec!["claude", "--", "text"],
            "'--'",
        ),
    ] {
        let (words, line) = call(&setting, tool, &program);
        assert!(words.is_empty(), "{tool} {program:?}: {words:?}");
        assert!(line.contains(why), "{line}");
    }
    // A longer option with the same start is a different option.
    let prefix = ["claude", "--remote-control-session-name-prefix", "x"];
    assert_eq!(call(&RemoteControl::On, "claude", &prefix).0.len(), 2);
}

#[test]
fn the_values_of_the_key() {
    let read = |text: &str| {
        let table: toml::Table = toml::from_str(&format!("v = {text}")).unwrap();
        RemoteControl::from_value(&table["v"])
    };
    assert_eq!(read("true"), Ok(RemoteControl::On));
    assert_eq!(read("false"), Ok(RemoteControl::Off));
    assert_eq!(read("\"box 1\""), Ok(RemoteControl::Named("box 1".into())));
    for bad in ["1", "\"\"", "\" \"", "\"--model\"", "\"a\\nb\""] {
        assert!(read(bad).is_err(), "{bad}");
    }
}
