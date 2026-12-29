//! Row 7: `entropy fetch` over https, from a server on this computer. The certificates in tests/https were made for this test alone
//! (see README.txt there). The authority that signed them is named to the command as a person names one: SSL_CERT_FILE, which takes the
//! place of the list of the computer for one run. No option turns the check of a certificate off, and there is no test of one.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

const KEY: &[u8] = include_bytes!("https/server-key.der");

/// What a server was asked: the heads of the requests that came whole.
type Asked = Arc<Mutex<Vec<String>>>;

/// A server over https with one certificate. It answers "/moved" by sending on to `on`, and everything else with a table.
fn server(cert: &[u8], on: &str) -> (String, Asked) {
    let certs = vec![CertificateDer::from(cert.to_vec())];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(KEY.to_vec()));
    let config = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(certs, key).unwrap();
    let (config, on) = (Arc::new(config), on.to_string());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("https://{}", l.local_addr().unwrap());
    let asked = Asked::default();
    let seen = asked.clone();
    std::thread::spawn(move || {
        for s in l.incoming().map_while(Result::ok) {
            let mut tls = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), s);
            let (mut head, mut one) = (Vec::<u8>::new(), [0u8; 1]);
            // Who does not accept the certificate goes away here, before a word of the request.
            while !head.ends_with(b"\r\n\r\n") && tls.read(&mut one).is_ok_and(|n| n == 1) {
                head.push(one[0]);
            }
            if !head.ends_with(b"\r\n\r\n") {
                continue;
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            let answer = if head.starts_with("GET /moved ") {
                format!("HTTP/1.1 302 Found\r\nLocation: {on}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            } else {
                "HTTP/1.1 200 OK\r\nContent-Type: text/csv\r\nContent-Length: 8\r\nConnection: close\r\n\r\na,b\n1,2\n".to_string()
            };
            seen.lock().unwrap().push(head);
            let _ = tls.write_all(answer.as_bytes());
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
    });
    (at, asked)
}

/// The command, with one authority that it trusts. The exit code, and all that it said.
fn fetch(d: &Path, authority: &str, args: &[&str]) -> (i32, String) {
    let ca = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/https").join(authority);
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).arg("fetch").args(args).current_dir(d)
        .env("HOME", me()).env("XDG_CONFIG_HOME", me()).env("APPDATA", me())
        .env("SSL_CERT_FILE", ca).env_remove("SSL_CERT_DIR").env("NO_PROXY", "127.0.0.1").env("MY_KEY", "s3cret").output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

#[test]
fn a_table_comes_over_https_from_a_server_whose_certificate_is_trusted() {
    let d = folder("https-good");
    let (at, asked) = server(include_bytes!("https/good.der"), "");
    let (code, said) = fetch(&d, "authority.pem", &[&format!("{at}/api?q=1"), "--token-env", "MY_KEY", "--to", "a.csv"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(std::fs::read_to_string(d.join("a.csv")).unwrap(), "a,b\n1,2\n");
    // 8 bytes came, and the address is named without what stands behind the question mark. The key is not printed.
    assert!(said.contains(&format!("Source: {at}/api, asked")) && said.contains(", 8 bytes, SHA-256") && !said.contains("s3cret"), "{said}");
    // The key went to the server, inside of the encrypted line.
    let asked = asked.lock().unwrap();
    assert!(asked.len() == 1 && asked[0].starts_with("GET /api?q=1 HTTP/1.1") && asked[0].lines().any(|l| l.eq_ignore_ascii_case("authorization: Bearer s3cret")), "{asked:?}");
}

/// A certificate that nobody vouches for, one of a different server, and one that ended on 1 January 2021. Each is refused before the
/// request is sent, so the key of the person does not go to that server, and no file is written.
#[test]
fn a_wrong_certificate_is_refused_and_the_server_is_told_nothing() {
    let d = folder("https-bad");
    let bad: [(&str, &[u8], &str, &str); 3] = [
        ("unknown authority", include_bytes!("https/good.der"), "other-authority.pem", "SSL_CERT_FILE"),
        ("wrong name", include_bytes!("https/wrong-name.der"), "authority.pem", "elsewhere.example"),
        ("expired", include_bytes!("https/expired.der"), "authority.pem", "expired"),
    ];
    for (what, cert, authority, word) in bad {
        let (at, asked) = server(cert, "");
        let (code, said) = fetch(&d, authority, &[&format!("{at}/api"), "--token-env", "MY_KEY", "--to", "no.csv"]);
        assert_eq!(code, 2, "{what}: {said}");
        assert!(said.contains("the certificate of the server was not accepted") && said.contains(word) && !said.contains("panicked"), "{what}: {said}");
        assert!(!d.join("no.csv").exists() && asked.lock().unwrap().is_empty(), "{what}");
    }
    // Only a certificate of an unknown authority is helped by naming an authority.
    let (at, _) = server(include_bytes!("https/expired.der"), "");
    assert!(!fetch(&d, "authority.pem", &[&at, "--to", "no.csv"]).1.contains("SSL_CERT_FILE"));
}

/// A server over https that sends on to an address without it: anybody on the way could change that answer, and the line with the source
/// said https. It is refused, and the second address is never asked.
#[test]
fn an_answer_over_https_is_not_taken_from_a_plain_address() {
    let d = folder("https-moved");
    let plain = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = format!("http://{}/a.csv?key=s3cret", plain.local_addr().unwrap());
    let calls = Arc::new(Mutex::new(0));
    let count = calls.clone();
    std::thread::spawn(move || {
        for mut s in plain.incoming().map_while(Result::ok) {
            *count.lock().unwrap() += 1;
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/csv\r\nContent-Length: 8\r\nConnection: close\r\n\r\na,b\n9,9\n");
        }
    });
    let (at, asked) = server(include_bytes!("https/good.der"), &to);
    let (code, said) = fetch(&d, "authority.pem", &[&format!("{at}/moved"), "--to", "m.csv"]);
    assert!(code == 2 && said.contains("which is not over https, so nothing was read") && !said.contains("s3cret"), "{code} {said}");
    assert!(!d.join("m.csv").exists() && *calls.lock().unwrap() == 0 && asked.lock().unwrap().len() == 1, "{said}");
    // Sent on to an address over https, it is read.
    let (far, _) = server(include_bytes!("https/good.der"), "");
    let (at, _) = server(include_bytes!("https/good.der"), &format!("{far}/a.csv"));
    let (code, said) = fetch(&d, "authority.pem", &[&format!("{at}/moved"), "--to", "m.csv"]);
    assert!(code == 0 && std::fs::read_to_string(d.join("m.csv")).unwrap() == "a,b\n1,2\n", "{code} {said}");
}
