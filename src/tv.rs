//! A Vizio TV's inputs, through its SmartCast API on the local network.
//!
//! The TV's certificate is self-signed, so the usual checks cannot vouch for it. It is pinned
//! instead: the TLS handshake fails unless the certificate has the configured SHA-256 fingerprint,
//! and the token is sent only after the handshake.

use crate::config::Tv;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, Error, SignatureScheme};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Fingerprint = [u8; 32];

/// 64 hex digits, with or without colons.
pub fn parse_fingerprint(s: &str) -> Result<Fingerprint, String> {
    let bad = || "tv.fingerprint: use the 64 hex digits from `towerview tv fingerprint`".to_string();
    let hex: String = s.trim().trim_start_matches("sha256:").chars().filter(|c| *c != ':').collect();
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let mut out = [0; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
    }
    Ok(out)
}

fn digest(cert: &[u8]) -> Fingerprint {
    let mut out = [0; 32];
    out.copy_from_slice(ring::digest::digest(&ring::digest::SHA256, cert).as_ref());
    out
}

#[derive(Debug)]
struct Pin {
    /// None: accept nothing, only note what the server presents.
    expect: Option<Fingerprint>,
    seen: Mutex<Option<Fingerprint>>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let got = digest(cert);
        if let Ok(mut s) = self.seen.lock() {
            *s = Some(got);
        }
        if self.expect == Some(got) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure))
        }
    }

    // The signatures prove that the TV holds the certificate's private key; a copied certificate fails here.
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// ring builds as a static binary with no extra tools. It is marked deprecated because it lacks
/// post-quantum key exchange, which these TVs do not have either.
#[allow(deprecated)]
fn provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn agent(expect: Option<Fingerprint>) -> Result<(ureq::Agent, Arc<Pin>), String> {
    let provider = Arc::new(provider());
    let pin = Arc::new(Pin { expect, seen: Mutex::new(None), provider: provider.clone() });
    let tls = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(pin.clone())
        .with_no_client_auth();
    // No redirects: the token must not follow one to another host.
    let agent = ureq::AgentBuilder::new().tls_config(Arc::new(tls)).https_only(true).redirects(0).timeout(Duration::from_secs(8)).build();
    Ok((agent, pin))
}

/// The certificate fingerprint a TV presents. The handshake is broken off, so nothing is sent.
pub fn fingerprint(address: &str) -> Result<String, String> {
    let (agent, pin) = agent(None)?;
    let result = agent.get(&format!("https://{address}/")).call();
    let seen = pin.seen.lock().ok().and_then(|s| *s);
    seen.map(|f| f.map(|b| format!("{b:02x}")).concat())
        .ok_or_else(|| format!("no certificate from {address}: {}", result.err().map_or("no answer".into(), |e| e.to_string())))
}

const INPUT: &str = "/menu_native/dynamic/tv_settings/devices/current_input";

fn call(tv: &Tv, body: Option<Value>) -> Result<Value, String> {
    if tv.fingerprint.is_empty() {
        return Err("certificate not pinned; run towerview tv fingerprint".into());
    }
    let expect = parse_fingerprint(&tv.fingerprint)?;
    let (agent, pin) = agent(Some(expect))?;
    let token = std::fs::read_to_string(&tv.token_file).map_err(|_| "token file not readable".to_string())?;
    let url = format!("https://{}{INPUT}", tv.address);
    let result = match body {
        None => agent.get(&url).set("AUTH", token.trim()).call(),
        Some(b) => agent.put(&url).set("AUTH", token.trim()).send_json(b),
    };
    match result {
        Ok(r) => r.into_json().map_err(|_| "answer not understood".into()),
        Err(_) if pin.seen.lock().is_ok_and(|s| s.is_some_and(|f| f != expect)) => Err("certificate changed, token not sent".into()),
        Err(ureq::Error::Status(401 | 403, _)) => Err("token refused".into()),
        Err(ureq::Error::Status(code, _)) => Err(format!("answered {code}")),
        Err(_) => Err("not answering".into()),
    }
}

/// The current input's name, and the hash the TV wants back when it is changed.
fn current(tv: &Tv) -> Result<(String, u64), String> {
    let v = call(tv, None)?;
    let item = &v["ITEMS"][0];
    match (item["VALUE"].as_str(), item["HASHVAL"].as_u64()) {
        (Some(name), Some(hash)) => Ok((crate::util::clean(name), hash)),
        _ => Err(outcome(&v).err().unwrap_or_else(|| "answer not understood".into())),
    }
}

fn outcome(v: &Value) -> Result<(), String> {
    match v.pointer("/STATUS/RESULT").and_then(Value::as_str) {
        Some("SUCCESS") => Ok(()),
        Some(other) => Err(crate::util::clean(&other.to_lowercase().replace('_', " "))),
        None => Err("answer not understood".into()),
    }
}

pub fn input(tv: &Tv) -> Result<String, String> {
    current(tv).map(|c| c.0)
}

/// Switch to `name`, e.g. "HDMI-1". Can take 16 s; call it off the UI thread.
pub fn switch(tv: &Tv, name: &str) -> Result<(), String> {
    let (_, hash) = current(tv)?;
    outcome(&call(tv, Some(json!({ "REQUEST": "MODIFY", "HASHVAL": hash, "VALUE": name })))?)
}

/// Our label for an input name; an unknown one stays as it is.
pub fn label(tv: &Tv, input: &str) -> String {
    tv.input.iter().find(|i| i.input == input).map_or_else(|| input.to_lowercase(), |i| i.label.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TvKind;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// A TLS server with a self-signed certificate; it reports each request it could read.
    fn fake_tv(answers: Vec<&'static str>) -> (String, String, mpsc::Receiver<String>) {
        let key = rcgen::generate_simple_self_signed(vec!["tv".to_string()]).unwrap();
        let cert = key.cert.der().clone();
        let print = digest(&cert).map(|b| format!("{b:02x}")).concat();
        let der = rustls::pki_types::PrivateKeyDer::try_from(key.signing_key.serialize_der()).unwrap();
        let conf = rustls::ServerConfig::builder_with_provider(Arc::new(provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], der)
            .unwrap();
        let conf = Arc::new(conf);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for a in answers {
                let (mut tcp, _) = l.accept().unwrap();
                let mut conn = rustls::ServerConnection::new(conf.clone()).unwrap();
                let mut s = rustls::Stream::new(&mut conn, &mut tcp);
                // Read the whole request: closing with unread data would reset the connection.
                let (mut got, mut buf) = (String::new(), [0; 4096]);
                let whole = |g: &str| {
                    let Some((head, body)) = g.split_once("\r\n\r\n") else { return false };
                    let length =
                        head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse::<usize>().ok());
                    body.len() >= length.unwrap_or(0) && !head.to_ascii_lowercase().contains("chunked") || body.ends_with("0\r\n\r\n")
                };
                while !whole(&got) {
                    match s.read(&mut buf) {
                        Ok(n) if n > 0 => got += &String::from_utf8_lossy(&buf[..n]),
                        _ => break,
                    }
                }
                if !got.is_empty() {
                    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{a}", a.len());
                    let _ = s.flush();
                }
                let _ = tx.send(got);
            }
        });
        (addr, print, rx)
    }

    fn tv(address: &str, fingerprint: &str, dir: &tempfile::TempDir) -> Tv {
        let token_file = dir.path().join("t");
        std::fs::write(&token_file, "SECRET\n").unwrap();
        Tv { kind: TvKind::Vizio, address: address.into(), token_file, fingerprint: fingerprint.into(), input: vec![] }
    }

    const NOW: &str = r#"{"STATUS":{"RESULT":"SUCCESS"},"ITEMS":[{"VALUE":"HDMI-2","HASHVAL":7}]}"#;

    #[test]
    fn the_right_certificate_gets_the_token() {
        let d = tempfile::tempdir().unwrap();
        let (addr, print, rx) = fake_tv(vec![NOW, NOW, r#"{"STATUS":{"RESULT":"SUCCESS"}}"#]);
        let tv = tv(&addr, &print, &d);
        assert_eq!(input(&tv).unwrap(), "HDMI-2");
        assert!(rx.recv().unwrap().contains("SECRET"));
        switch(&tv, "HDMI-1").unwrap();
        rx.recv().unwrap();
        assert!(rx.recv().unwrap().starts_with("PUT "));
    }

    #[test]
    fn a_different_certificate_never_gets_the_token() {
        let d = tempfile::tempdir().unwrap();
        let (addr, _, rx) = fake_tv(vec![NOW]);
        assert_eq!(input(&tv(&addr, &"ab".repeat(32), &d)).unwrap_err(), "certificate changed, token not sent");
        assert_eq!(rx.recv().unwrap(), "");
    }

    #[test]
    fn no_pin_means_no_connection() {
        let d = tempfile::tempdir().unwrap();
        assert!(input(&tv("127.0.0.1:1", "", &d)).unwrap_err().contains("not pinned"));
    }

    #[test]
    fn fingerprint_is_read_without_sending_anything() {
        let (addr, print, rx) = fake_tv(vec![NOW]);
        assert_eq!(fingerprint(&addr).unwrap(), print);
        assert_eq!(rx.recv().unwrap(), "");
    }

    #[test]
    fn fingerprint_formats() {
        assert_eq!(parse_fingerprint(&"AB:".repeat(32)).unwrap(), [0xab; 32]);
        assert!(parse_fingerprint("abc").is_err());
    }
}
