#[cfg(unix)]
#[test]
fn programs_run_until_they_end() {
    use super::run;

    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_str().unwrap().to_owned();
    // The file says so right afterwards only if the action waited for the program.
    let script = format!("sleep 0.1; echo done > {path}");
    run("sh", &["-c".into(), script]).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "done\n");

    run("false", &[]).unwrap();
    assert!(run("qlover-no-such-program", &[]).is_err());
}
