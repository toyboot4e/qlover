use super::*;
use crate::update::releases::test::serve;

/// Downloads a path of a server with one file.
fn read(path: &str, body: &[u8]) -> Result<Vec<u8>, DownloadError> {
    let url = serve(vec![("/file".to_owned(), body.to_vec())]);
    get(&format!("{url}{path}"), |body| {
        let mut read = Vec::new();
        body.read_to_end(&mut read).map(|_| read)
    })
}

#[test]
fn a_file_is_read_as_it_is() {
    let body = (0..300_000).map(|i| (i % 251) as u8).collect::<Vec<_>>();
    assert_eq!(read("/file", &body).unwrap(), body);
}

#[test]
fn a_missing_file_is_told_from_other_errors() {
    let result = read("/other", b"");
    assert!(matches!(result, Err(DownloadError::NotFound)), "{result:?}");
    let result = get("http://127.0.0.1:1/file", |_| Ok(()));
    assert!(
        matches!(result, Err(DownloadError::Failed(_))),
        "{result:?}"
    );
}
