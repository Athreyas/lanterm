//! The repository must stay free of anybody's real network details.

use std::path::Path;
use std::process::Command;

fn private_address(word: &str) -> bool {
    let parts: Vec<Option<u8>> = word.split('.').map(|p| p.parse().ok()).collect();
    match parts[..] {
        [Some(a), Some(b), Some(_), Some(_)] => {
            a == 10 || (a == 172 && (16..32).contains(&b)) || (a == 192 && b == 168) || (a == 100 && (64..128).contains(&b))
        }
        _ => false,
    }
}

fn hardware_address(word: &str) -> bool {
    let p: Vec<&str> = word.split([':', '-']).collect();
    p.len() == 6 && p.iter().all(|x| x.len() == 2 && x.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[test]
fn no_private_addresses() {
    assert!(private_address("10.1.2.3") && !private_address("192.0.2.10") && !private_address("127.0.0.1"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let Ok(out) = Command::new("git").args(["ls-files", "-z"]).current_dir(root).output() else { return };
    for file in String::from_utf8_lossy(&out.stdout).split('\0').filter(|f| !f.is_empty() && *f != "Cargo.lock" && *f != "tests/repo.rs") {
        let text = String::from_utf8_lossy(&std::fs::read(root.join(file)).unwrap_or_default()).to_string();
        for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || ".:-".contains(c))) {
            let host = word.split(':').next().unwrap_or("").trim_matches('.');
            assert!(!private_address(host) && !hardware_address(word), "{file}: {word}");
        }
        assert!(!file.ends_with(".token"), "{file}");
    }
}
