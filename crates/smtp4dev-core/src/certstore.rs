//! Loading TLS certificates from PKCS#12/PFX files, PEM files, and the Windows
//! certificate store using CryptoAPI/CNG, returning rustls certificate/key
//! material. Mirrors `CertificateHelper` and ASP.NET Kestrel certificate loading.
use anyhow::{anyhow, bail, Context, Result};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

pub struct LoadedCertificate {
    pub certs: Vec<CertificateDer<'static>>,
    pub key: PrivateKeyDer<'static>,
}

impl LoadedCertificate {
    pub fn from_der(cert_der: Vec<u8>, key_pkcs8: Vec<u8>) -> Self {
        Self {
            certs: vec![CertificateDer::from(cert_der)],
            key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_pkcs8)),
        }
    }
}

/// Loads a PEM certificate chain (and optional chain certificates) and private
/// key. If `key_bytes` is `None`, the private key is read from `cert_bytes`.
pub fn load_pem(cert_bytes: &[u8], key_bytes: Option<&[u8]>) -> Result<LoadedCertificate> {
    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut std::io::Cursor::new(cert_bytes))
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("Parsing PEM certificate")?;
    if certs.is_empty() {
        bail!("Certificate file contains no CERTIFICATE PEM block");
    }
    let key_source = key_bytes.unwrap_or(cert_bytes);
    let key = rustls_pemfile::private_key(&mut std::io::Cursor::new(key_source))
        .context("Parsing PEM private key")?
        .ok_or_else(|| anyhow!("Certificate file has no private key"))?;
    Ok(LoadedCertificate { certs, key })
}

/// Writes a passwordless PKCS#12/PFX container compatible with the reference
/// .NET `CertificateHelper` self-signed certificate files.
pub fn write_pfx(cert_der: &[u8], key_pkcs8: &[u8]) -> Result<Vec<u8>> {
    use p12_keystore::{Certificate, KeyStore, KeyStoreEntry, LocalKeyId, PrivateKey, PrivateKeyChain};

    let cert = Certificate::from_der(cert_der).map_err(|e| anyhow!("Encoding self-signed certificate in PFX: {e}"))?;
    let key = PrivateKey::from_der(key_pkcs8).map_err(|e| anyhow!("Encoding self-signed private key in PFX: {e}"))?;
    let chain = PrivateKeyChain::new(LocalKeyId(vec![1, 2, 3, 4]), key, [cert]);
    let mut keystore = KeyStore::new();
    keystore.add_entry("smtp4dev", KeyStoreEntry::PrivateKeyChain(chain));
    // Use the legacy PKCS#12 algorithms so Windows CryptoAPI imports the key
    // into the exportable legacy provider (matching .NET's PFX output).
    use p12_keystore::{EncryptionAlgorithm, MacAlgorithm};
    keystore
        .writer("")
        .encryption_algorithm(EncryptionAlgorithm::PbeWithShaAnd3KeyTripleDesCbc)
        .mac_algorithm(MacAlgorithm::HmacSha1)
        .write()
        .map_err(|e| anyhow!("Writing self-signed PFX: {e}"))
}

fn sha1_thumbprint_hex(thumbprint: &str) -> Result<Vec<u8>> {
    let cleaned: String = thumbprint.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if cleaned.is_empty() || cleaned.len() % 2 != 0 {
        bail!("Invalid certificate thumbprint '{thumbprint}'");
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for i in (0..cleaned.len()).step_by(2) {
        out.push(u8::from_str_radix(&cleaned[i..i + 2], 16).map_err(|e| anyhow!(e))?);
    }
    Ok(out)
}

fn der_len(len: usize) -> Vec<u8> {
    if len < 0x80 {
        vec![len as u8]
    } else if len < 0x100 {
        vec![0x81, len as u8]
    } else {
        vec![0x82, ((len >> 8) & 0xff) as u8, (len & 0xff) as u8]
    }
}

fn der_integer_be(bytes_be: &[u8]) -> Vec<u8> {
    let mut b = bytes_be.to_vec();
    while b.len() > 1 && b[0] == 0 {
        b.remove(0);
    }
    let mut out = vec![0x02];
    if b.first().is_some_and(|x| x & 0x80 != 0) {
        out.extend(der_len(b.len() + 1));
        out.push(0);
    } else {
        out.extend(der_len(b.len()));
    }
    out.extend(b);
    out
}

fn little_to_be(bytes: &[u8]) -> Vec<u8> {
    let mut v = bytes.to_vec();
    v.reverse();
    v
}

fn wrap_sequence(body: &[u8]) -> Vec<u8> {
    let mut out = vec![0x30];
    out.extend(der_len(body.len()));
    out.extend_from_slice(body);
    out
}

/// Converts a CryptoAPI `PRIVATEKEYBLOB` (RSA2) into an unencrypted PKCS#8
/// `PrivateKeyInfo` containing a PKCS#1 `RSAPrivateKey`.
fn capi_private_blob_to_pkcs8(blob: &[u8]) -> Result<Vec<u8>> {
    if blob.len() < 20 || &blob[8..12] != b"RSA2" {
        bail!("Unsupported CryptoAPI private key blob");
    }
    let bitlen = u32::from_le_bytes(blob[12..16].try_into().unwrap()) as usize;
    let pubexp = u32::from_le_bytes(blob[16..20].try_into().unwrap());
    let n_len = bitlen / 8;
    let half = bitlen / 16;
    let mut off = 20usize;
    let take_be = |off: &mut usize, len: usize| -> Result<Vec<u8>> {
        if *off + len > blob.len() {
            bail!("Truncated CryptoAPI private key blob");
        }
        let v = little_to_be(&blob[*off..*off + len]);
        *off += len;
        Ok(v)
    };
    let n = take_be(&mut off, n_len)?;
    let p = take_be(&mut off, half)?;
    let q = take_be(&mut off, half)?;
    let dp = take_be(&mut off, half)?;
    let dq = take_be(&mut off, half)?;
    let qinv = take_be(&mut off, half)?;
    let d = take_be(&mut off, n_len)?;
    let e_be = pubexp.to_be_bytes();

    // PKCS#1 RSAPrivateKey ::= SEQUENCE { version, n, e, d, p, q, dP, dQ, qInv }
    let mut pkcs1_body = der_integer_be(&[0]);
    pkcs1_body.extend(der_integer_be(&n));
    pkcs1_body.extend(der_integer_be(&e_be));
    pkcs1_body.extend(der_integer_be(&d));
    pkcs1_body.extend(der_integer_be(&p));
    pkcs1_body.extend(der_integer_be(&q));
    pkcs1_body.extend(der_integer_be(&dp));
    pkcs1_body.extend(der_integer_be(&dq));
    pkcs1_body.extend(der_integer_be(&qinv));
    let pkcs1 = wrap_sequence(&pkcs1_body);

    // PrivateKeyInfo ::= SEQUENCE { version 0, AlgorithmIdentifier(rsaEncryption), OCTET STRING pkcs1 }
    let mut keyinfo = der_integer_be(&[0]);
    // 30 0d 06 09 2a 86 48 86 f7 0d 01 01 01 05 00
    keyinfo.extend_from_slice(&[0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00]);
    keyinfo.push(0x04);
    keyinfo.extend(der_len(pkcs1.len()));
    keyinfo.extend_from_slice(&pkcs1);
    Ok(wrap_sequence(&keyinfo))
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Security::Cryptography::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn cert_bytes(ctx: *const CERT_CONTEXT) -> Vec<u8> {
        unsafe {
            if ctx.is_null() || (*ctx).pbCertEncoded.is_null() || (*ctx).cbCertEncoded == 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts((*ctx).pbCertEncoded, (*ctx).cbCertEncoded as usize).to_vec()
        }
    }

    unsafe fn export_private_key(ctx: *const CERT_CONTEXT) -> Result<Vec<u8>> {
        let mut handle: HCRYPTPROV_OR_NCRYPT_KEY_HANDLE = 0;
        let mut keyspec: CERT_KEY_SPEC = 0;
        let mut caller_free: BOOL = 0;
        let ok = CryptAcquireCertificatePrivateKey(
            ctx,
            CRYPT_ACQUIRE_ALLOW_NCRYPT_KEY_FLAG,
            null(),
            &mut handle,
            &mut keyspec,
            &mut caller_free,
        );
        if ok == 0 {
            bail!("Failed to acquire certificate private key (Win32 error {})", unsafe { GetLastError() });
        }
        if keyspec == CERT_NCRYPT_KEY_SPEC {
            let nkey = handle as NCRYPT_KEY_HANDLE;
            let mut needed: u32 = 0;
            let status = NCryptExportKey(nkey, 0, NCRYPT_PKCS8_PRIVATE_KEY_BLOB, null(), null_mut(), 0, &mut needed, 0);
            if status != 0 {
                if caller_free != 0 {
                    NCryptFreeObject(nkey);
                }
                bail!("NCryptExportKey size query failed (status 0x{status:08x})");
            }
            let mut buf = vec![0u8; needed as usize];
            let mut written: u32 = 0;
            let status = NCryptExportKey(nkey, 0, NCRYPT_PKCS8_PRIVATE_KEY_BLOB, null(), buf.as_mut_ptr(), needed, &mut written, 0);
            if caller_free != 0 {
                NCryptFreeObject(nkey);
            }
            if status != 0 {
                bail!("NCryptExportKey PKCS8 export failed (status 0x{status:08x})");
            }
            buf.truncate(written as usize);
            return Ok(buf);
        }
        // Legacy CryptoAPI provider
        let mut hkey: usize = 0;
        if CryptGetUserKey(handle, keyspec, &mut hkey) == 0 {
            if caller_free != 0 {
                CryptReleaseContext(handle, 0);
            }
            bail!("CryptGetUserKey failed (Win32 error {})", unsafe { GetLastError() });
        }
        let mut needed: u32 = 0;
        let _ = CryptExportKey(hkey, 0, PRIVATEKEYBLOB, 0, null_mut(), &mut needed);
        let mut blob = vec![0u8; needed as usize];
        let ok = CryptExportKey(hkey, 0, PRIVATEKEYBLOB, 0, blob.as_mut_ptr(), &mut needed);
        let _ = CryptDestroyKey(hkey);
        if caller_free != 0 {
            let _ = CryptReleaseContext(handle, 0);
        }
        if ok == 0 {
            bail!("CryptExportKey failed (Win32 error {})", unsafe { GetLastError() });
        }
        blob.truncate(needed as usize);
        capi_private_blob_to_pkcs8(&blob)
    }

    unsafe fn context_to_loaded(ctx: *const CERT_CONTEXT) -> Result<LoadedCertificate> {
        let cert_der = unsafe { cert_bytes(ctx) };
        if cert_der.is_empty() {
            bail!("Certificate context has no certificate bytes");
        }
        let key_pkcs8 = unsafe { export_private_key(ctx)? };
        Ok(LoadedCertificate::from_der(cert_der, key_pkcs8))
    }

    pub fn load_pfx(pfx: &[u8], password: &str) -> Result<LoadedCertificate> {
        unsafe {
            let blob = CRYPT_INTEGER_BLOB { cbData: pfx.len() as u32, pbData: pfx.as_ptr() as *mut u8 };
            let pw = wide(password);
            // Prefer the legacy CryptoAPI provider for imported keys: persisted CNG
            // keys created by PFXImportCertStore do not support plaintext PKCS#8 export.
            let mut flags = CRYPT_EXPORTABLE;
            let mut store = PFXImportCertStore(&blob, pw.as_ptr(), flags);
            if store.is_null() {
                flags = CRYPT_EXPORTABLE | PKCS12_PREFER_CNG_KSP;
                store = PFXImportCertStore(&blob, pw.as_ptr(), flags);
            }
            if store.is_null() {
                flags = CRYPT_EXPORTABLE | PKCS12_ALWAYS_CNG_KSP;
                store = PFXImportCertStore(&blob, pw.as_ptr(), flags);
            }
            if store.is_null() {
                flags = 0;
                store = PFXImportCertStore(&blob, pw.as_ptr(), flags);
            }
            if store.is_null() {
                bail!("Failed to open PFX/PKCS#12 certificate (wrong password or invalid data; Win32 error {})", unsafe { GetLastError() });
            }
            let mut result = Err(anyhow!("PFX/PKCS#12 file contains no certificate with a private key"));
            let mut last_err: Option<anyhow::Error> = None;
            let mut ctx = CertEnumCertificatesInStore(store, null());
            let mut count = 0usize;
            while !ctx.is_null() {
                count += 1;
                match context_to_loaded(ctx) {
                    Ok(loaded) => {
                        result = Ok(loaded);
                        CertFreeCertificateContext(ctx);
                        break;
                    }
                    Err(e) => last_err = Some(e),
                }
                ctx = CertEnumCertificatesInStore(store, ctx);
            }
            if let Some(e) = last_err {
                if result.is_err() {
                    result = Err(anyhow!("PFX/PKCS#12 contains {count} certificate(s) but none could be used: {e}"));
                }
            }
            CertCloseStore(store, 0);
            result
        }
    }

    pub fn load_store(thumbprint: Option<&str>, subject: Option<&str>, store_name: &str, location: &str) -> Result<LoadedCertificate> {
        unsafe {
            let loc_flag = match location.trim().to_ascii_lowercase().as_str() {
                "localmachine" => CERT_SYSTEM_STORE_LOCAL_MACHINE,
                "currentuser" | "" => CERT_SYSTEM_STORE_CURRENT_USER,
                other => bail!("Unsupported certificate store location '{other}' (expected CurrentUser or LocalMachine)"),
            };
            let store_name = if store_name.trim().is_empty() { "My" } else { store_name.trim() };
            let store_w = wide(store_name);
            let store = CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                0,
                0,
                loc_flag | CERT_STORE_READONLY_FLAG | CERT_STORE_OPEN_EXISTING_FLAG,
                store_w.as_ptr() as *const c_void,
            );
            if store.is_null() {
                bail!("Failed to open certificate store '{store_name}' at {location} (Win32 error {})", unsafe { GetLastError() });
            }
            let ctx = if let Some(tp) = thumbprint.filter(|s| !s.trim().is_empty()) {
                let hash = match sha1_thumbprint_hex(tp) {
                    Ok(h) => h,
                    Err(e) => {
                        CertCloseStore(store, 0);
                        return Err(e);
                    }
                };
                let blob = CRYPT_INTEGER_BLOB { cbData: hash.len() as u32, pbData: hash.as_ptr() as *mut u8 };
                CertFindCertificateInStore(
                    store,
                    X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                    0,
                    CERT_FIND_HASH,
                    &blob as *const _ as *const c_void,
                    null(),
                )
            } else if let Some(subj) = subject.filter(|s| !s.trim().is_empty()) {
                let subj_w = wide(subj);
                CertFindCertificateInStore(
                    store,
                    X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                    0,
                    CERT_FIND_SUBJECT_STR_W,
                    subj_w.as_ptr() as *const c_void,
                    null(),
                )
            } else {
                // Enumerate first certificate with a private key.
                let mut c = CertEnumCertificatesInStore(store, null());
                let mut found = null_mut();
                while !c.is_null() {
                    if context_to_loaded(c).is_ok() {
                        found = c;
                        break;
                    }
                    c = CertEnumCertificatesInStore(store, c);
                }
                found
            };
            if ctx.is_null() {
                CertCloseStore(store, 0);
                bail!("No matching certificate found in store '{store_name}' at {location}");
            }
            let result = context_to_loaded(ctx);
            CertFreeCertificateContext(ctx);
            CertCloseStore(store, 0);
            result
        }
    }
}

#[cfg(windows)]
pub fn load_store(thumbprint: Option<&str>, subject: Option<&str>, store_name: &str, location: &str) -> Result<LoadedCertificate> {
    crate::certstore::win::load_store(thumbprint, subject, store_name, location)
}

fn load_pfx_p12(pfx: &[u8], password: &str) -> Result<LoadedCertificate> {
    use p12_keystore::Pkcs12Archive;

    let archive = Pkcs12Archive::from_pkcs12(pfx, password)
        .map_err(|e| anyhow!("Failed to open PFX/PKCS#12 certificate: {e}"))?;
    let key_bag = archive
        .keys
        .first()
        .ok_or_else(|| anyhow!("PFX/PKCS#12 certificate contains no private key"))?;
    if archive.certs.is_empty() {
        bail!("PFX/PKCS#12 certificate contains no certificates");
    }

    let mut ordered = Vec::new();
    if let Some(key_id) = key_bag.local_key_id.as_ref() {
        if let Some(leaf) = archive.certs.iter().find(|c| c.local_key_id.as_deref() == Some(key_id.as_ref())) {
            ordered.push(leaf);
            // Follow issuer links to include intermediates and the root once.
            while let Some(current) = ordered.last().copied() {
                let issuer_name = current.cert.issuer();
                if issuer_name == current.cert.subject() {
                    break;
                }
                let Some(next) = archive.certs.iter().find(|c| {
                    c.cert.subject() == issuer_name && !ordered.iter().any(|seen| seen.cert == c.cert)
                }) else {
                    break;
                };
                ordered.push(next);
            }
        }
    }
    if ordered.is_empty() {
        // Some PFX producers omit localKeyId; use bag order (leaf first).
        ordered.extend(archive.certs.iter());
    }

    let certs: Vec<CertificateDer<'static>> = ordered
        .into_iter()
        .map(|bag| CertificateDer::from(bag.cert.as_der().to_vec()))
        .collect();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_bag.key.as_der().to_vec()));
    Ok(LoadedCertificate { certs, key })
}

/// Parses PKCS#12/PFX in pure Rust first (supports legacy and PBES2 encryption),
/// with the Windows CryptoAPI importer retained as a fallback for PFX files
/// that only the platform provider can decode.
pub fn load_pfx(pfx: &[u8], password: &str) -> Result<LoadedCertificate> {
    match load_pfx_p12(pfx, password) {
        Ok(loaded) => Ok(loaded),
        Err(p12_err) => {
            #[cfg(windows)]
            {
                crate::certstore::win::load_pfx(pfx, password).map_err(|win_err| {
                    anyhow!("Failed to open PFX/PKCS#12 certificate: {p12_err}; Windows CryptoAPI fallback failed: {win_err}")
                })
            }
            #[cfg(not(windows))]
            {
                Err(p12_err)
            }
        }
    }
}

#[cfg(not(windows))]
pub fn load_store(_thumbprint: Option<&str>, _subject: Option<&str>, _store_name: &str, _location: &str) -> Result<LoadedCertificate> {
    bail!("Windows certificate store loading is only available on Windows")
}
