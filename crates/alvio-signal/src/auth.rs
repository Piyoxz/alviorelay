//! Pure-Rust authentication verifier supporting `no_auth`, `api_key`, and HS256 JWT tokens.

use alvio_core::{AlvioError, AlvioResult, AuthConfig};
use alvio_protocol::PeerRole;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<Sha256>;

/// JWT payload claims accepted by AlvioRelay signaling servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlvioJwtClaims {
    pub sub: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default)]
    pub role: PeerRole,
    pub exp: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nbf: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iss: Option<String>,
}

/// Verified caller identity attached to a signaling WebSocket connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedIdentity {
    pub subject: Option<String>,
    pub name: Option<String>,
    pub allowed_room: Option<String>,
    pub role: PeerRole,
}

#[derive(Debug, Serialize, Deserialize)]
struct JwtHeader {
    alg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    typ: Option<String>,
}

/// Configured signaling authentication strategy.
#[derive(Debug, Clone)]
pub enum AuthVerifier {
    NoAuth,
    ApiKey(String),
    JwtHs256(String),
}

impl AuthVerifier {
    /// Creates an open verifier allowing unauthenticated joins.
    pub fn no_auth() -> Self {
        Self::NoAuth
    }

    /// Builds an [`AuthVerifier`] from [`AuthConfig`].
    pub fn from_config(cfg: &AuthConfig) -> AlvioResult<Self> {
        match cfg.provider.as_str() {
            "no_auth" => Ok(Self::NoAuth),
            "api_key" => {
                let key = cfg
                    .secret_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AlvioError::Config(
                            "api_key auth provider requires auth.secret_key".to_string(),
                        )
                    })?;
                Ok(Self::ApiKey(key.to_string()))
            }
            "jwt" => {
                let secret = cfg
                    .secret_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AlvioError::Config("jwt auth provider requires auth.secret_key".to_string())
                    })?;
                Ok(Self::JwtHs256(secret.to_string()))
            }
            other => Err(AlvioError::Config(format!(
                "Unsupported auth.provider '{other}': expected 'no_auth', 'jwt', or 'api_key'"
            ))),
        }
    }

    /// Returns `true` when callers must present a valid credential before joining a room.
    pub fn is_required(&self) -> bool {
        !matches!(self, Self::NoAuth)
    }

    /// Verifies an optional credential string and returns the caller's identity and role.
    pub fn verify_token(&self, token: Option<&str>) -> AlvioResult<VerifiedIdentity> {
        match self {
            Self::NoAuth => Ok(VerifiedIdentity {
                subject: None,
                name: None,
                allowed_room: None,
                role: PeerRole::Participant,
            }),
            Self::ApiKey(expected) => {
                let provided = token
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AlvioError::Authentication("Missing API key token".to_string())
                    })?;
                if constant_time_eq_hashed(expected.as_bytes(), provided.as_bytes()) {
                    Ok(VerifiedIdentity {
                        subject: None,
                        name: None,
                        allowed_room: None,
                        role: PeerRole::Participant,
                    })
                } else {
                    Err(AlvioError::Authentication(
                        "Invalid API key token".to_string(),
                    ))
                }
            }
            Self::JwtHs256(secret) => {
                let jwt = token
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AlvioError::Authentication("Missing JWT token".to_string()))?;
                verify_hs256_jwt(secret, jwt, current_unix_secs())
            }
        }
    }

    /// Signs a HS256 JWT token using `secret` and `claims`.
    pub fn sign_hs256(secret: &str, claims: &AlvioJwtClaims) -> AlvioResult<String> {
        let header = JwtHeader {
            alg: "HS256".to_string(),
            typ: Some("JWT".to_string()),
        };
        let header_json = serde_json::to_vec(&header)
            .map_err(|e| AlvioError::Internal(format!("JWT header encode error: {e}")))?;
        let claims_json = serde_json::to_vec(claims)
            .map_err(|e| AlvioError::Internal(format!("JWT claims encode error: {e}")))?;

        let header_b64 = URL_SAFE_NO_PAD.encode(header_json);
        let claims_b64 = URL_SAFE_NO_PAD.encode(claims_json);
        let signing_input = format!("{header_b64}.{claims_b64}");

        let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
            .map_err(|e| AlvioError::Internal(format!("JWT HMAC key error: {e}")))?;
        mac.update(signing_input.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());

        Ok(format!("{signing_input}.{sig_b64}"))
    }
}

fn verify_hs256_jwt(secret: &str, token: &str, now_secs: u64) -> AlvioResult<VerifiedIdentity> {
    let mut parts = token.split('.');
    let (Some(header_b64), Some(claims_b64), Some(sig_b64), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(AlvioError::Authentication(
            "Malformed JWT format".to_string(),
        ));
    };

    let header_bytes = URL_SAFE_NO_PAD
        .decode(header_b64)
        .map_err(|_| AlvioError::Authentication("Invalid JWT header encoding".to_string()))?;
    let header: JwtHeader = serde_json::from_slice(&header_bytes)
        .map_err(|_| AlvioError::Authentication("Invalid JWT header JSON".to_string()))?;
    if header.alg != "HS256" {
        return Err(AlvioError::Authentication(format!(
            "Unsupported JWT alg '{}': expected HS256",
            header.alg
        )));
    }

    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| AlvioError::Authentication("Invalid JWT signature encoding".to_string()))?;
    let signing_input = format!("{header_b64}.{claims_b64}");
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|e| AlvioError::Internal(format!("JWT HMAC key error: {e}")))?;
    mac.update(signing_input.as_bytes());
    mac.verify_slice(&sig_bytes)
        .map_err(|_| AlvioError::Authentication("Invalid JWT signature".to_string()))?;

    let claims_bytes = URL_SAFE_NO_PAD
        .decode(claims_b64)
        .map_err(|_| AlvioError::Authentication("Invalid JWT claims encoding".to_string()))?;
    let claims: AlvioJwtClaims = serde_json::from_slice(&claims_bytes)
        .map_err(|_| AlvioError::Authentication("Invalid JWT claims JSON".to_string()))?;

    if now_secs >= claims.exp {
        return Err(AlvioError::Authentication("JWT token expired".to_string()));
    }
    if let Some(nbf) = claims.nbf {
        if now_secs < nbf {
            return Err(AlvioError::Authentication(
                "JWT token is not valid yet".to_string(),
            ));
        }
    }

    Ok(VerifiedIdentity {
        subject: Some(claims.sub),
        name: claims.name,
        allowed_room: claims.room,
        role: claims.role,
    })
}

/// Constant-time comparison using SHA-256 digests and volatile byte reads.
pub fn constant_time_eq_hashed(a: &[u8], b: &[u8]) -> bool {
    let ha = Sha256::digest(a);
    let hb = Sha256::digest(b);
    let mut diff = 0u8;
    for (x, y) in ha.iter().zip(hb.iter()) {
        let xv = std::hint::black_box(*x);
        let yv = std::hint::black_box(*y);
        diff |= xv ^ yv;
    }
    std::hint::black_box(diff) == 0 && a.len() == b.len()
}

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_auth_and_api_key() {
        let open = AuthVerifier::no_auth();
        assert!(!open.is_required());
        assert!(open.verify_token(None).is_ok());

        let api = AuthVerifier::ApiKey("super-secret-key".to_string());
        assert!(api.is_required());
        assert!(api.verify_token(Some("super-secret-key")).is_ok());
        assert!(api.verify_token(Some("wrong-key")).is_err());
        assert!(api.verify_token(None).is_err());
    }

    #[test]
    fn test_jwt_hs256_sign_verify_and_rejections() {
        let secret = "alvio-test-jwt-secret-key";
        let verifier = AuthVerifier::JwtHs256(secret.to_string());
        let now = current_unix_secs();

        let claims = AlvioJwtClaims {
            sub: "user-1".to_string(),
            name: Some("Alice".to_string()),
            room: Some("room-1".to_string()),
            role: PeerRole::Host,
            exp: now + 3600,
            nbf: Some(now.saturating_sub(10)),
            iss: Some("alvio".to_string()),
        };

        let token = AuthVerifier::sign_hs256(secret, &claims).unwrap();
        let identity = verifier.verify_token(Some(&token)).unwrap();
        assert_eq!(identity.subject.as_deref(), Some("user-1"));
        assert_eq!(identity.allowed_room.as_deref(), Some("room-1"));
        assert_eq!(identity.role, PeerRole::Host);

        let tampered = format!("{token}x");
        assert!(verifier.verify_token(Some(&tampered)).is_err());

        let expired = AlvioJwtClaims {
            exp: now.saturating_sub(10),
            ..claims.clone()
        };
        let expired_tok = AuthVerifier::sign_hs256(secret, &expired).unwrap();
        assert!(verifier.verify_token(Some(&expired_tok)).is_err());

        let none_hdr = URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT"}"#);
        let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
        let none_tok = format!("{none_hdr}.{body}.");
        assert!(verifier.verify_token(Some(&none_tok)).is_err());
    }
}
