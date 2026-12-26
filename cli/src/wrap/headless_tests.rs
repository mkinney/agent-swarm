//! Tests of the hidden terminal of `coor wrap --headless` (headless.rs, NeoTech/agent-swarm#678).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("coor-678-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_screen_answers_the_questions_of_the_tool() {
    let mut screen = Screen::new();
    assert_eq!(screen.process(b"\x1b[6n"), b"\x1b[1;1R");
    assert_eq!(screen.process(b"\x1b[5;7Hab\x1b[6n"), b"\x1b[5;9R");
    assert_eq!(screen.process(b"\x1b[5n\x1b[c"), b"\x1b[0n\x1b[?1;2c");
    // A question that comes in two reads.
    assert!(screen.process(b"\x1b[").is_empty());
    assert_eq!(screen.process(b"0c"), b"\x1b[?1;2c");
    // The last column: the cursor waits behind the edge.
    screen.process(b"\x1b[H");
    screen.process("x".repeat(usize::from(SIZE.0)).as_bytes());
    assert_eq!(screen.process(b"\x1b[6n"), b"\x1b[1;200R");
    // Other questions get no answer, and an answer is not a question.
    assert!(screen
        .process(b"\x1b[?6n\x1b[>c\x1b[>0q\x1b[?u\x1b[0n")
        .is_empty());
}

#[test]
fn the_answers_are_no_keys_of_a_user() {
    let mut input = super::super::input::Input::default();
    for answer in [&b"\x1b[1;1R"[..], b"\x1b[5;9R", b"\x1b[0n", b"\x1b[?1;2c"] {
        assert!(input.feed(answer).key.is_none(), "{answer:?}");
    }
}

#[test]
fn the_input_gives_each_answer_and_then_the_end() {
    let (tx, rx) = mpsc::channel();
    let mut input = Input {
        answers: rx,
        rest: Vec::new(),
    };
    tx.send(b"abcde".to_vec()).unwrap();
    drop(tx);
    let mut buf = [0u8; 3];
    assert_eq!(input.read(&mut buf).unwrap(), 3);
    assert_eq!(&buf, b"abc");
    assert_eq!(input.read(&mut buf).unwrap(), 2);
    assert_eq!(&buf[..2], b"de");
    assert_eq!(input.read(&mut buf).unwrap(), 0);
}

#[test]
fn the_file_has_the_last_screen_and_only_the_user_can_read_it() {
    let dir = folder("screen");
    let file = dir.join("wrap").join(SCREEN_FILE);
    let log = Log::open(&dir.join("wrap").join("monitor.log")).unwrap();
    let (mut terminal, saver) = terminal(file.clone(), log);
    assert_eq!((terminal.size)(), Some(SIZE));
    let long = "old text\r\n".repeat(20);
    terminal.output.write_all(long.as_bytes()).unwrap();
    let start = std::time::Instant::now();
    while !std::fs::read_to_string(&file).is_ok_and(|text| text.contains("old text")) {
        assert!(start.elapsed() < Duration::from_secs(10), "no screen file");
        std::thread::sleep(Duration::from_millis(20));
    }
    terminal
        .output
        .write_all("\x1b[2J\x1b[H❯ new   \r\n\r\n  end".as_bytes())
        .unwrap();
    saver.finish();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "❯ new\n\n  end\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_part_of_a_file_that_a_stopped_coor_left_is_not_in_the_screen() {
    let dir = folder("left");
    let file = dir.join(SCREEN_FILE);
    std::fs::write(file.with_extension("new"), "a part of an old screen").unwrap();
    save(&file, "screen\n").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "screen\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_at_the_name_of_the_file_is_replaced_and_not_followed() {
    let dir = folder("link");
    let other = dir.join("other");
    std::fs::write(&other, "keep").unwrap();
    let file = dir.join("wrap").join(SCREEN_FILE);
    std::fs::create_dir(dir.join("wrap")).unwrap();
    std::os::unix::fs::symlink(&other, &file).unwrap();
    save(&file, "screen\n").unwrap();
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "screen\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_start_lines_name_the_steps_of_a_person() {
    let lines = start_lines("claude", Path::new("/h/wrap/screen.txt"));
    assert!(lines[0].contains("200x50") && lines[0].contains("/h/wrap/screen.txt"));
    for step in ["one time by hand", "log in", "trust of the folder"] {
        assert!(lines[1].contains(step), "{}", lines[1]);
    }
}
