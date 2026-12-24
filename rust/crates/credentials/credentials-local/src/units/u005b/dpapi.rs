use std::{io, path::Path, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

pub(super) const EXTENSION: &str = "dpapi";

pub(super) fn protected_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == EXTENSION)
}

fn transform(bytes: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(io::Error::other)?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    // DPAPI allocates the returned blob and binds protected data to this user.
    let ok = unsafe {
        if encrypt {
            CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if output.pbData.is_null() {
        return Ok(Vec::new());
    }
    let result = unsafe {
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        result
    };
    Ok(result)
}

pub(super) fn protect(bytes: &[u8]) -> io::Result<Vec<u8>> {
    transform(bytes, true)
}

pub(super) fn unprotect(bytes: &[u8]) -> io::Result<String> {
    String::from_utf8(transform(bytes, false)?).map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidData, "invalid protected credential encoding")
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn protected_document_round_trips_and_refuses_cleartext() {
        let fixture = b"refs:\n  TEST_EXAMPLE: fixture-only\n";
        let protected = super::protect(fixture).unwrap();
        assert_ne!(fixture.as_slice(), protected);
        assert_eq!(super::unprotect(&protected).unwrap().as_bytes(), fixture);
        assert!(super::unprotect(fixture).is_err());
    }
}
