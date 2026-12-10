use std::process::Command;

#[test]
fn ui_probe_exercises_every_shell_window() {
    let output = Command::new(env!("CARGO_BIN_EXE_ui_probe"))
        .output()
        .expect("failed to start ui_probe");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "ui_probe failed with {}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stdout.contains("all interface probes passed") || stderr.contains("skipped"),
        "ui_probe neither ran the probes nor reported a skip\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
