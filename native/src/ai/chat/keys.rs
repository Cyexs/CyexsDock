//! The assistants' keys, in Windows' Credential Manager and nowhere else:
//! never in a file, the log or an event. 1.x kept them under the same names.

use windows::Win32::Security::Credentials::{CRED_PERSIST_ENTERPRISE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use windows::core::{HSTRING, PWSTR, Result};

use super::Provider;

const SERVICE: &str = "Cyexs AI";

fn target(p: Provider) -> String {
    format!("{}.{SERVICE}", p.id())
}

pub fn read_at(target: &str) -> Option<String> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = found.as_ref()?;
        let blob = if c.CredentialBlob.is_null() { &[][..] } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize) };
        let wide: Vec<u16> = blob.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        CredFree(found as *const _);
        String::from_utf16(&wide).ok().filter(|k| !k.is_empty())
    }
}

fn write_at(target: &str, user: &str, key: &str) -> Result<()> {
    let mut blob: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut target, mut user) = (wide(target), wide(user));
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_ENTERPRISE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }
}

fn remove_at(target: &str) -> Result<()> {
    unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) }
}

pub fn read(p: Provider) -> Option<String> {
    read_at(&target(p))
}

pub fn write(p: Provider, key: &str) -> Result<()> {
    write_at(&target(p), p.id(), key)
}

pub fn remove(p: Provider) -> Result<()> {
    remove_at(&target(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_and_removed_under_the_names_of_1x() {
        assert_eq!(target(Provider::Claude), "anthropic.Cyexs AI");
        let t = format!("test-{}.{SERVICE}", std::process::id());
        assert_eq!(read_at(&t), None);
        write_at(&t, "test", "kéy-123").unwrap();
        assert_eq!(read_at(&t).as_deref(), Some("kéy-123"));
        remove_at(&t).unwrap();
        assert_eq!(read_at(&t), None);
    }
}
