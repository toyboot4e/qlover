use std::{
    io::{BufRead, BufReader, Read},
    net::TcpListener,
    sync::mpsc,
    thread,
};

use super::*;

/// Serves one request with a status, and returns the URL with what receives its head and body.
fn serve(status: &'static str) -> (String, mpsc::Receiver<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let (sender, requests) = mpsc::channel();
    thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            reader.read_line(&mut head).unwrap();
        }
        let head = head.to_lowercase();
        let length = head.split("content-length: ").nth(1).unwrap();
        let length = length.lines().next().unwrap().parse().unwrap();
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        write!(stream, "HTTP/1.1 {status}\r\nConnection: close\r\n\r\n").unwrap();
        let _ = sender.send((head, String::from_utf8(body).unwrap()));
    });
    (url, requests)
}

#[test]
fn a_body_is_sent_as_it_is() {
    let (url, requests) = serve("204 No Content");
    let body = format!("{{\"message\": \"@日本語 \\n{}\"}}\r\n", "a".repeat(20_000));
    assert_eq!(send(&url, &body), Ok(()));
    let (head, sent) = requests.recv().unwrap();
    assert!(head.starts_with("post / "), "{head}");
    assert!(
        head.contains("content-type: application/json\r\n"),
        "{head}"
    );
    assert_eq!(sent, body);
}

#[test]
fn a_refusal_is_told_by_its_status() {
    let failed = |reason: &str| SendError::Failed(reason.to_owned());
    for (status, error) in [
        ("429 Too Many Requests", SendError::TooMany),
        ("503 Service Unavailable", SendError::Full),
        ("200 OK", failed("the server answered 200")),
        ("400 Bad Request", failed("the server answered 400")),
    ] {
        assert_eq!(send(&serve(status).0, "{}"), Err(error), "{status}");
    }
}

#[test]
fn a_server_that_is_not_there_fails() {
    let result = send("http://127.0.0.1:1/", "{}");
    assert!(
        matches!(&result, Err(SendError::Failed(reason)) if !reason.is_empty()),
        "{result:?}"
    );
}
