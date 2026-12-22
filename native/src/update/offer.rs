//! What `latest.json` offers, in the form Tauri's updater reads: CyexsDock 1.x
//! takes its updates from the same file.

use minisign_verify::{PublicKey, Signature};
use serde_json::Value;

/// The public half of the key releases are signed with.
const KEY: &str = include_str!("../../res/update-key.txt");
const PLATFORM: &str = "windows-x86_64";

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    pub url: String,
    /// Of the setup, as minisign writes it.
    pub signature: String,
}

/// "2.0.1"; anything else is no version.
fn version(s: &str) -> Option<[u32; 3]> {
    let mut it = s.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let v = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(v)
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let value = |c: u8| {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    };
    let (mut out, mut bits, mut n) = (Vec::new(), 0u32, 0);
    for c in s.trim().trim_end_matches('=').bytes() {
        bits = (bits << 6 | u32::from(value(c)?)) & 0xFF_FFFF;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

pub fn read(v: &Value) -> Option<Offer> {
    let p = v.get("platforms")?.get(PLATFORM)?;
    let text = |v: &Value, key: &str| v.get(key)?.as_str().map(String::from);
    let signature = String::from_utf8(base64(&text(p, "signature")?)?).ok()?;
    let (number, url) = (text(v, "version")?, text(p, "url")?);
    version(&number)?;
    Some(Offer { version: number, url, signature })
}

impl Offer {
    pub fn newer_than(&self, current: &str) -> bool {
        version(&self.version) > version(current)
    }

    /// Whether `file` is what the project signed.
    pub fn signed(&self, file: &[u8]) -> bool {
        let (Ok(key), Ok(sig)) = (PublicKey::decode(KEY.trim()), Signature::decode(&self.signature)) else { return false };
        key.verify(file, &sig, false).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1.11.1's own entry: the format and the key are the ones 1.x uses.
    const REAL: &str = r#"{"version":"1.11.1","platforms":{"windows-x86_64":{"signature":"dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUWkpTeUJYOW1KV0NuYXFNNWlLRnMvd2hNa0hadGFkUFFabFhWSGN3aVdSMSt2QnlBQUpOZWV3L0RZNXBSNXdNYUg1aisyYVp0dm93bUZUQ1paMU9TaUNBZEhCc1RST1FVPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk1OTY1MjE2CWZpbGU6Q3lleHNEb2NrXzEuMTEuMV94NjQtc2V0dXAuZXhlCkNDaWMyN2NXbnVHR3FiQ0xBa24yeWt2UWNqRVZHOUs4aHh5MnlGMnMvNk1DOVZFcmVKU2xyM1JodG90anE2ekRIcFB1RVZOZFpJWlJVRTlVdWlTbEFnPT0K","url":"https://github.com/Cyexs/CyexsDock/releases/download/v1.11.1/CyexsDock-Setup-1.11.1.exe"}}}"#;

    #[test]
    fn reads_the_release_file_1x_reads() {
        let o = read(&serde_json::from_str(REAL).unwrap()).unwrap();
        assert_eq!(o.version, "1.11.1");
        assert!(o.signature.starts_with("untrusted comment:"));
        assert!(PublicKey::decode(KEY.trim()).is_ok() && Signature::decode(&o.signature).is_ok());
        assert!(!o.signed(b"something else"));
        for bad in [r#"{"version":"2.0.0"}"#, r#"{"version":"soon","platforms":{"windows-x86_64":{"signature":"QQ==","url":"u"}}}"#] {
            assert_eq!(read(&serde_json::from_str(bad).unwrap()), None);
        }
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        let o = |v: &str| Offer { version: v.into(), url: String::new(), signature: String::new() };
        assert!(o("2.0.1").newer_than("2.0.0") && o("2.10.0").newer_than("2.9.9"));
        assert!(!o("2.0.0").newer_than("2.0.0") && !o("1.11.1").newer_than("2.0.0"));
    }

    #[test]
    fn base64_is_read_whole_or_not_at_all() {
        assert_eq!(base64("Q3lleHM=").unwrap(), b"Cyexs");
        assert_eq!(base64("QQ==").unwrap(), b"A");
        assert_eq!(base64("Q*=="), None);
    }
}
