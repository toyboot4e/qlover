use std::{
    io, thread,
    time::{Duration, Instant},
};

use super::{Remote, send, send_to};

/// Waits for a number of commands.
fn receive(remote: &Remote, count: usize) -> Vec<String> {
    let start = Instant::now();
    let mut found = Vec::new();
    while found.len() < count && start.elapsed() < Duration::from_secs(10) {
        found.extend(remote.commands());
        thread::sleep(Duration::from_millis(1));
    }
    found
}

#[test]
fn commands_arrive_in_order_at_the_one_listener_of_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    assert!(send(dir.path(), "lookup").is_err());
    let remote = Remote::listen(dir.path()).unwrap();
    let second = Remote::listen(dir.path()).unwrap_err();
    assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
    let sent = ["lookup", "set_config:'undo_levels':7", "toggle"];
    for command in sent {
        send(dir.path(), command).unwrap();
    }
    assert_eq!(receive(&remote, 3), sent);

    let other = tempfile::tempdir().unwrap();
    let other_remote = Remote::listen(other.path()).unwrap();
    send(other.path(), "focus").unwrap();
    assert_eq!(receive(&other_remote, 1), ["focus"]);
    assert_eq!(remote.commands().count(), 0);
}

#[test]
fn listeners_of_other_names_share_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::listen(dir.path()).unwrap();
    assert!(send_to(dir.path(), "window", "focus").is_err());
    let window = Remote::listen_as(dir.path(), "window").unwrap();
    let second = Remote::listen_as(dir.path(), "window").unwrap_err();
    assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
    send_to(dir.path(), "window", "focus").unwrap();
    assert_eq!(receive(&window, 1), ["focus"]);
    assert_eq!(remote.commands().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_socket_left_behind_gives_way() {
    let dir = tempfile::tempdir().unwrap();
    // Dropping the listener of the standard library leaves its file.
    drop(std::os::unix::net::UnixListener::bind(dir.path().join("qlover.sock")).unwrap());
    assert!(send(dir.path(), "lookup").is_err());
    let remote = Remote::listen(dir.path()).unwrap();
    send(dir.path(), "lookup").unwrap();
    assert_eq!(receive(&remote, 1), ["lookup"]);
}

#[test]
fn a_frontend_listens_unless_another_does_or_the_directory_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let remote = Remote::listen_or_log(dir.path()).unwrap();
    assert!(Remote::listen_or_log(dir.path()).is_none());
    send(dir.path(), "lookup").unwrap();
    assert_eq!(receive(&remote, 1), ["lookup"]);
    assert!(Remote::listen_or_log(&dir.path().join("none")).is_none());
}
