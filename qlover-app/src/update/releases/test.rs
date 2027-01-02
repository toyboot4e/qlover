use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::Path,
    process::Command,
    sync::Mutex,
    thread,
};

use minisign::{KeyAlgorithm, KeyPair};
use proptest::prelude::*;
use test_strategy::proptest;

use super::*;

/// Serves files by their paths on a port of this computer, and returns the URL.
pub(crate) fn serve(files: Vec<(String, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            lines.find(|line| line.as_ref().unwrap().is_empty());
            let path = request.split(' ').nth(1).unwrap();
            let found = files.iter().find(|(name, _)| name == path);
            let (status, body) = match found {
                Some((_, body)) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", [].as_slice()),
            };
            let length = body.len();
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            );
            // A client that refuses the body closes early.
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    url
}

/// Returns an archive of a program as `scripts/release.ts` packs it.
fn pack(dir: &Path, program: &str, text: &str) -> Vec<u8> {
    let root = dir.join("packed");
    let path = root.join(program);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    let archive = dir.join("archive");
    let tar = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .args([&root, Path::new(".")])
        .status();
    assert!(tar.unwrap().success());
    fs::read(archive).unwrap()
}

/// Returns the releases with one of a version, whose archive is what the manifest tells unless it
/// is `broken`.
fn release(version: &str, platform: &str, archive: &[u8], broken: bool) -> Releases {
    let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let (size, sha256) = (archive.len(), manifest::hex(&Sha256::digest(archive)));
    let manifest = format!(
        r#"{{"version": "{version}", "files": {{"{platform}": {{"name": "q.tar.gz", "size": {size}, "sha256": "{sha256}"}}}}}}"#
    );
    let signature = minisign::sign(None, &pair.sk, manifest.as_bytes(), None, None).unwrap();
    let mut archive = archive.to_vec();
    if broken {
        *archive.last_mut().unwrap() ^= 1;
    }
    let url = serve(vec![
        (format!("/latest/download/{MANIFEST}"), manifest.into()),
        (
            format!("/latest/download/{MANIFEST}.minisig"),
            signature.into_string().into(),
        ),
        (format!("/download/v{version}/q.tar.gz"), archive),
    ]);
    Releases::new(&url, &pair.pk.to_box().unwrap().into_string())
}

#[test]
fn a_release_takes_the_place_of_the_program() {
    for broken in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let place = Place::of_test(dir.path().join("program"));
        fs::write(dir.path().join("program"), "old").unwrap();
        let archive = pack(dir.path(), "qlover", "new");
        let releases = release("0.2.0", &platform(), &archive, broken);
        let release = releases.newer_than("0.1.0").unwrap().unwrap();
        assert_eq!(release.version, Version::new(0, 2, 0));
        assert!(release.page.ends_with("/tag/v0.2.0"));
        let parts = Mutex::new(Vec::new());
        let result = releases.install(&release, &place, &|part| parts.lock().unwrap().push(part));
        assert_eq!(matches!(result, Err(UpdateError::Broken)), broken);
        assert_eq!(result.is_ok(), !broken, "{result:?}");
        let text = fs::read_to_string(dir.path().join("program")).unwrap();
        assert_eq!(text, if broken { "old" } else { "new" });
        let parts = parts.into_inner().unwrap();
        assert!(parts.is_sorted());
        assert_eq!(parts.last(), Some(&1.0));
    }
}

/// Checks that a file counts only with the size and the hash of the manifest.
#[proptest]
fn only_the_file_of_the_manifest_counts(body: Vec<u8>, other: Vec<u8>) {
    let file = ReleaseFile {
        name: "file".to_owned(),
        size: body.len() as u64,
        sha256: manifest::hex(&Sha256::digest(&body)),
    };
    let mut kept = Vec::new();
    let is_same = copy(body.as_slice(), &file, &mut kept, &|_| {}).unwrap();
    prop_assert!(is_same);
    prop_assert_eq!(&kept, &body);
    let is_same = copy(other.as_slice(), &file, &mut Vec::new(), &|_| {}).unwrap();
    prop_assert_eq!(is_same, other == body);
}

#[test]
fn only_a_newer_release_is_told() {
    let releases = release("0.2.0", &platform(), b"x", false);
    let is_told = |version| releases.newer_than(version).unwrap().is_some();
    assert!(is_told("0.1.9"));
    assert!(is_told("0.2.0-rc.1"));
    assert!(!is_told("0.2.0"));
    assert!(!is_told("0.10.0"));
}

#[test]
fn a_release_without_this_platform_is_an_error() {
    let releases = release("0.2.0", "amiga", b"x", false);
    let result = releases.newer_than("0.1.0");
    assert!(matches!(result, Err(UpdateError::NoFile(_))), "{result:?}");
}

#[test]
fn nothing_is_told_before_the_first_release() {
    let releases = Releases::new(&serve(Vec::new()), PUBLIC_KEY);
    assert_eq!(releases.newer_than("0.1.0").unwrap(), None);
}
