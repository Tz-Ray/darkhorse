//! Runs the program as somebody would who types a command.

use std::process::{Command, Output};

fn run(line: &str) -> Output {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    Command::new(env!("CARGO_BIN_EXE_darkhorse")).args(line.split_whitespace()).current_dir(root).output().expect("it runs")
}

fn answer(line: &str) -> String {
    let done = run(line);
    assert!(done.status.success(), "{line}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).expect("text")
}

/// One line says what is wrong, and nothing else happens.
#[test]
fn what_is_not_possible_is_refused() {
    let folder = std::env::temp_dir().join(format!("darkhorse-{}", std::process::id()));
    let learn = |options: &str| format!("learn {} --generations 1 --games 200 {options}", folder.display());
    let small = "--board 2x4 --pieces KGCP";
    for (line, problem) in [
        ("solve --boards 2x3 --pieces KP".into(), "--boards"),
        ("solve --board 2x2 --pieces KP --count 5".into(), "--count"),
        ("solve --board 9x9".into(), "--board 9x9"),
        ("solve".into(), "more than 11 pieces"),
        ("judge nets/4x8.net".into(), "more than 11 pieces"),
        (format!("judge nets/4x8.net {small}"), "32 squares"),
        (format!("judge random:1 {small} --count 0"), "--count 0"),
        ("duel random:1 random:2 --count 0".into(), "--count 0"),
        ("games random:1 --count 0".into(), "--count 0"),
        ("endgames --board 1x2".into(), "2 squares"),
        ("endgames --board 2x2 --most 5".into(), "4 squares"),
        (learn(&format!("{small} --from nets/4x8.net")), "32 squares"),
        (learn("--from random:x"), "invalid"),
        (learn(&format!("{small} --batch 4")), "--batch 4"),
        (learn(&format!("{small} --keep 0")), "--keep 0"),
    ] {
        let done = run(&line);
        let said = String::from_utf8_lossy(&done.stderr);
        assert_eq!(done.status.code(), Some(1), "{line}: {said}");
        assert!(done.stdout.is_empty() && said.lines().count() == 1 && said.contains(problem), "{line}: {said}");
    }
    assert!(!folder.exists(), "nothing was learned");
}

#[test]
fn a_command_with_too_many_words_gets_the_help_text() {
    for line in ["", "solve 2x3 --pieces KP", "duel random:1", "endgames 3", "play --board 2x3"] {
        let done = run(line);
        assert_eq!(done.status.code(), Some(1), "{line}");
        assert!(String::from_utf8_lossy(&done.stderr).starts_with("darkhorse solve\n"), "{line}");
    }
}

#[test]
fn games_can_begin_in_strange_positions() {
    let file = std::env::temp_dir().join(format!("darkhorse-{}.games", std::process::id()));
    answer(&format!("games random:1 --board 2x3 --pieces KCP --count 10 --heat 0.1 --strange 0.5 --trust 0.5 --out {}", file.display()));
    assert!(std::fs::metadata(&file).expect("a file").len() > 0);
    std::fs::remove_file(file).expect("it can be removed");
}

/// The first row of the table in README.md, and the corner that is mentioned below it
#[test]
fn the_small_board_is_worth_what_the_readme_says() {
    let solved = answer("solve --board 2x4 --pieces KGCP --threads 2");
    let word = |line: usize, at: usize| solved.lines().nth(line).and_then(|line| line.split_whitespace().nth(at)).expect("a word");
    let (worth, corner) = (word(0, 4), word(2, 0).replace('-', "−"));
    let positions: u32 = word(4, 0).parse().expect("a number");
    let positions = format!("{},{:03},{:03}", positions / 1_000_000, positions / 1000 % 1000, positions % 1000);
    let readme = include_str!("../../../README.md");
    for text in [
        format!("| 2×4 | K G C P | {worth} | {positions} |"),
        format!("solves the whole game first: {positions} positions"),
        format!("worth {corner},"),
    ] {
        assert!(readme.contains(&text), "{text}");
    }
}

#[test]
fn either_colour_stands_for_both() {
    let [red, black, both] = ["KP", "kp", "KPkp"].map(|pieces| answer(&format!("solve --board 2x2 --pieces {pieces}")));
    assert!(red == black && red == both, "{red}{black}{both}");
}
