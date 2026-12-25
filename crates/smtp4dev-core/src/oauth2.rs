//! OAuth2/XOAUTH2 access-token validation matching the reference
//! `OAuth2TokenValidator`: OpenID Connect discovery, JWKS retrieval, RSA
//! signature verification, lifetime/issuer/audience checks and subject-claim
//! extraction with the same 5-minute clock skew.
use base64::Engine as _;
use chrono::Utc;
use ring::signature::{UnparsedPublicKey, RSA_PKCS1_2048_8192_SHA256, RSA_PKCS1_2048_8192_SHA384, RSA_PKCS1_2048_8192_SHA512};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct OAuth2Validation {
    pub is_valid: bool,
    pub subject: Option<String>,
    pub error: Option<String>,
}

fn fail(msg: impl Into<String>) -> OAuth2Validation {
    OAuth2Validation { is_valid: false, subject: None, error: Some(msg.into()) }
}

fn b64url_decode(s: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(s.trim_end_matches('='))
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(s))
        .map_err(|e| format!("invalid base64url: {e}"))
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

fn der_integer(bytes: &[u8]) -> Vec<u8> {
    let mut b = bytes.to_vec();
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

/// Builds a PKCS#1 RSAPublicKey DER structure from JWK `n` and `e`.
fn rsa_public_key_der(n: &[u8], e: &[u8]) -> Vec<u8> {
    let mut body = der_integer(n);
    body.extend(der_integer(e));
    let mut out = vec![0x30];
    out.extend(der_len(body.len()));
    out.extend(body);
    out
}

fn oauth_agent() -> ureq::Agent {
    // Same default trust as the reference HttpClient (public roots) plus optional
    // SSL_CERT_FILE roots for private/test authorities.
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Ok(path) = std::env::var("SSL_CERT_FILE") {
        if let Ok(data) = std::fs::read(path) {
            let mut reader = &data[..];
            for cert in rustls_pemfile::certs(&mut reader).flatten() {
                let _ = roots.add(cert);
            }
        }
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("rustls default protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    ureq::AgentBuilder::new()
        .tls_config(Arc::new(tls))
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
}

fn http_get_json(url: &str) -> Result<Value, String> {
    if !url.to_ascii_lowercase().starts_with("https://") {
        return Err(format!("The address specified '{url}' is not valid as per HTTPS scheme"));
    }
    let resp = oauth_agent().get(url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("HTTP {code} fetching {url}"),
        ureq::Error::Transport(t) => format!("fetching {url}: {t}"),
    })?;
    resp.into_json::<Value>().map_err(|e| format!("invalid JSON from {url}: {e}"))
}

fn json_u64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_u64().map(|x| x as i64)).or_else(|| v.as_f64().map(|x| x as i64))
}

/// Validates an OAuth2 access token against the configured authority.
/// Mirrors `OAuth2TokenValidator.ValidateTokenAsync`.
pub fn validate_token(token: &str, authority: &str, audience: &str, issuer: &str) -> OAuth2Validation {
    if token.trim().is_empty() {
        return fail("Token is null or empty");
    }
    if authority.trim().is_empty() {
        return fail("OAuth2Authority is not configured");
    }
    let metadata_url = format!("{}/.well-known/openid-configuration", authority.trim().trim_end_matches('/'));
    let metadata = match http_get_json(&metadata_url) {
        Ok(v) => v,
        Err(e) => return fail(format!("Token validation error: {e}")),
    };
    let jwks_uri = metadata.get("jwks_uri").and_then(Value::as_str).unwrap_or("").to_string();
    if jwks_uri.is_empty() {
        return fail("Token validation error: OpenID configuration has no jwks_uri");
    }
    let configured_issuer = metadata.get("issuer").and_then(Value::as_str).unwrap_or("").to_string();
    let jwks = match http_get_json(&jwks_uri) {
        Ok(v) => v,
        Err(e) => return fail(format!("Token validation error: {e}")),
    };

    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() != 3 {
        return fail("Token validation error: malformed JWT");
    }
    let header: Value = match b64url_decode(parts[0]).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => return fail(format!("Token validation error: {e}")),
    };
    let payload: Value = match b64url_decode(parts[1]).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => return fail(format!("Token validation error: {e}")),
    };
    let signature = match b64url_decode(parts[2]) {
        Ok(v) => v,
        Err(e) => return fail(format!("Token validation error: {e}")),
    };
    let alg = header.get("alg").and_then(Value::as_str).unwrap_or("");
    let verification_alg = match alg {
        "RS256" => &RSA_PKCS1_2048_8192_SHA256 as &dyn ring::signature::VerificationAlgorithm,
        "RS384" => &RSA_PKCS1_2048_8192_SHA384,
        "RS512" => &RSA_PKCS1_2048_8192_SHA512,
        other => return fail(format!("Token validation error: unsupported algorithm '{other}'")),
    };
    let kid = header.get("kid").and_then(Value::as_str);
    let keys = jwks.get("keys").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut verified = false;
    for key in keys {
        if key.get("kty").and_then(Value::as_str) != Some("RSA") {
            continue;
        }
        // The reference TokenValidationParameters has no issuer-signing-key resolver
        // restriction by kid: all configured signing keys are tried. Keep that behavior.
        let _ = kid;
        let (Some(n), Some(e)) = (key.get("n").and_then(Value::as_str), key.get("e").and_then(Value::as_str)) else { continue; };
        let (Ok(n), Ok(e)) = (b64url_decode(n), b64url_decode(e)) else { continue; };
        let der = rsa_public_key_der(&n, &e);
        let signing_input = format!("{}.{}", parts[0], parts[1]);
        let public_key = UnparsedPublicKey::new(verification_alg, &der);
        if public_key.verify(signing_input.as_bytes(), &signature).is_ok() {
            verified = true;
            break;
        }
    }
    if !verified {
        return fail("Invalid token signature");
    }

    // Lifetime with 5 minute clock skew, as TokenValidationParameters.ClockSkew.
    let now = Utc::now().timestamp();
    let Some(exp) = payload.get("exp").and_then(json_u64) else {
        return fail("Token validation error: token has no expiration");
    };
    let nbf = payload.get("nbf").and_then(json_u64);
    if let Some(nbf) = nbf {
        // Matches Microsoft.IdentityModel: NotBefore later than Expires fails lifetime validation.
        if nbf > exp {
            return fail("Token validation error: Lifetime validation failed");
        }
    }
    if now > exp + 300 {
        return fail("Token expired");
    }
    if let Some(nbf) = nbf {
        if now + 300 < nbf {
            return fail("Token validation error: token is not yet valid");
        }
    }
    let expected_issuer = if issuer.trim().is_empty() { configured_issuer.as_str() } else { issuer.trim() };
    let token_issuer = payload.get("iss").and_then(Value::as_str).unwrap_or("");
    if expected_issuer.is_empty() || token_issuer != expected_issuer {
        return fail(format!("Invalid token issuer: '{token_issuer}'"));
    }
    if !audience.trim().is_empty() {
        let aud_ok = match payload.get("aud") {
            Some(Value::String(s)) => s == audience,
            Some(Value::Array(a)) => a.iter().any(|x| x.as_str() == Some(audience)),
            _ => false,
        };
        if !aud_ok {
            return fail("Invalid token audience");
        }
    }

    let subject_claims = [
        "preferred_username",
        "email",
        "upn",
        "sub",
        "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/nameidentifier",
        "nameid",
    ];
    let subject = subject_claims.iter().find_map(|k| payload.get(*k).and_then(Value::as_str).filter(|s| !s.trim().is_empty())).map(|s| s.to_string());
    match subject {
        Some(s) => OAuth2Validation { is_valid: true, subject: Some(s), error: None },
        None => fail("Token does not contain a valid subject claim (sub, email, preferred_username, upn, or NameIdentifier)"),
    }
}
