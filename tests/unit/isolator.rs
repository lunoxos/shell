use super::{failures_after, restart_delay, spawn};
use std::{
    ffi::OsString,
    io::{Read, Write},
    time::Duration,
};

fn shell(script: &str) -> Vec<OsString> {
    vec![OsString::from("sh"), OsString::from("-c"), OsString::from(script)]
}

#[test]
fn a_crashing_plugin_waits_twice_as_long_after_each_crash_up_to_30_seconds() {
    let delays: Vec<u64> = (0..8).map(|failures| restart_delay(failures).as_secs()).collect();
    assert_eq!(delays, [1, 2, 4, 8, 16, 30, 30, 30]);
}

#[test]
fn a_plugin_that_ran_for_a_minute_restarts_after_one_second_again() {
    assert_eq!(failures_after(4, Duration::from_secs(60)), 0);
    assert_eq!(failures_after(4, Duration::from_secs(59)), 4);
}

#[test]
fn a_plugin_runs_in_its_own_process_and_reports_how_it_ended() {
    let mut quits = spawn(&shell("exit 0"), &[]).expect("sh should start");
    assert_ne!(quits.id(), std::process::id());
    assert!(quits.wait().unwrap().success());
    let mut crashes = spawn(&shell("kill -SEGV $$"), &[]).expect("sh should start");
    assert!(!crashes.wait().unwrap().success());
}

#[test]
fn the_shell_talks_to_a_plugin_over_its_stdin_and_stdout_and_tells_it_who_it_is() {
    let mut child = spawn(&shell("read line; echo \"got $line $LUNOX_PLUGIN_ID\""), &[("LUNOX_PLUGIN_ID".to_string(), "clock".into())]).expect("sh should start");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"hello\n").unwrap();
    drop(stdin);
    let mut answer = String::new();
    child.stdout.take().unwrap().read_to_string(&mut answer).unwrap();
    assert_eq!(answer, "got hello clock\n");
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_plugin_without_a_command_is_not_started() {
    assert!(spawn(&[], &[]).is_err());
}
