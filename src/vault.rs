use crate::{cloud::Account, probe::Receiver};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::Path,
};

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Vault {
    pub accounts: Vec<Account>,
    pub receiver: Option<Receiver>,
}
impl Vault {
    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
            Ok(bytes) => Ok(serde_json::from_slice(&protect(path, bytes, false)?)?),
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let store = || -> io::Result<()> {
            let encrypted = protect(path, serde_json::to_vec(self)?, true)?;
            let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            tmp.write_all(&encrypted)?;
            tmp.as_file().sync_all()?;
            tmp.persist(path)?;
            Ok(())
        };
        store().map_err(|_| "无法写入受保护的账号文件，请检查当前用户和目录权限".into())
    }
}

#[cfg(windows)]
fn protect(_: &Path, mut bytes: Vec<u8>, encrypt: bool) -> io::Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes
            .len()
            .try_into()
            .map_err(|_| io::Error::other("file too large"))?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // DPAPI owns the result buffer until LocalFree. Use current-user scope, no UI.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
    }
}

#[cfg(not(windows))]
fn protect(path: &Path, mut bytes: Vec<u8>, encrypt: bool) -> io::Result<Vec<u8>> {
    use ring::{
        aead::*,
        rand::{SecureRandom, SystemRandom},
    };
    use std::os::unix::fs::PermissionsExt;
    let key_file = std::env::var_os("SKYDECK_KEY_FILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| path.with_extension("key"));
    let bad = || io::Error::other("无法打开密钥或校验账号库");
    if encrypt && !key_file.try_exists()? {
        let mut key = [0u8; 32];
        SystemRandom::new().fill(&mut key).map_err(|_| bad())?;
        let mut tmp = tempfile::NamedTempFile::new_in(key_file.parent().unwrap())?;
        tmp.write_all(&key)?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(&key_file)?;
    }
    if key_file.metadata()?.permissions().mode() & 0o077 != 0 {
        return Err(bad());
    }
    let key = LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &std::fs::read(key_file)?).map_err(|_| bad())?,
    );
    let aad = Aad::from(b"Skydeck vault v1");
    if encrypt {
        let mut n = [0u8; 12];
        SystemRandom::new().fill(&mut n).map_err(|_| bad())?;
        key.seal_in_place_append_tag(Nonce::assume_unique_for_key(n), aad, &mut bytes)
            .map_err(|_| bad())?;
        Ok([n.as_slice(), &bytes].concat())
    } else {
        if bytes.len() < 28 {
            return Err(bad());
        }
        let (n, buf) = bytes.split_at_mut(12);
        let nonce = Nonce::try_assume_unique_for_key(n).map_err(|_| bad())?;
        Ok(key
            .open_in_place(nonce, aad, buf)
            .map_err(|_| bad())?
            .to_vec())
    }
}
