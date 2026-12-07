//! OIDC client: discovery, JWKS, local RS256 validation, code exchange,
//! introspection and revocation (ADR-0108). Endpoints come from
//! `/.well-known/openid-configuration`, never hard-coded.

use std::collections::HashMap;
use std::sync::RwLock;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::Deserialize;

use super::config::AuthError;

/// OIDC discovery metadata (the fields lisage needs).
#[derive(Debug, Clone, Deserialize)]
pub struct Endpoints {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub introspection_endpoint: Option<String>,
    #[serde(default)]
    pub revocation_endpoint: Option<String>,
    #[serde(default)]
    pub end_session_endpoint: Option<String>,
}

/// A JSON Web Key (RSA public key components, base64url no-pad).
#[derive(Debug, Clone, Deserialize)]
pub struct Jwk {
    pub kty: String,
    pub kid: Option<String>,
    pub n: String,
    pub e: String,
}

#[derive(Debug, Deserialize)]
struct Jwks {
    keys: Vec<Jwk>,
}

/// Token endpoint response.
#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub id_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
}

/// Introspection response (M3-2 consumes `active`/`sub`/`aud`).
#[derive(Debug, Deserialize)]
pub struct Introspection {
    pub active: bool,
    #[serde(default)]
    pub sub: Option<String>,
    #[serde(default)]
    pub aud: Option<serde_json::Value>,
}

/// The id-token claims lisage relies on; issuer/audience/expiry/nonce are
/// enforced by [`jsonwebtoken::Validation`] itself.
#[derive(Debug, Deserialize)]
pub struct IdTokenClaims {
    pub sub: String,
    pub nonce: Option<String>,
}

/// The OIDC client: one per process, JWKS and discovery cached.
pub struct OidcClient {
    http: reqwest::Client,
    issuer: String,
    client_id: String,
    client_secret: String,
    endpoints: RwLock<Option<Endpoints>>,
    jwks: RwLock<Option<HashMap<Option<String>, DecodingKey>>>,
}

impl OidcClient {
    /// A client for the given issuer and confidential web client.
    pub fn new(issuer: &str, client_id: &str, client_secret: &str) -> Result<Self, AuthError> {
        let http = reqwest::Client::builder()
            .build()
            .map_err(|error| AuthError::Idp(format!("http client: {error}")))?;
        Ok(Self {
            http,
            issuer: issuer.trim_end_matches('/').to_string(),
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
            endpoints: RwLock::new(None),
            jwks: RwLock::new(None),
        })
    }

    /// A client with pre-seeded endpoints (tests: no network discovery).
    pub fn with_endpoints(mut self, endpoints: Endpoints) -> Self {
        self.endpoints = RwLock::new(Some(endpoints));
        self
    }

    /// Discovery metadata, fetched once then cached.
    pub async fn endpoints(&self) -> Result<Endpoints, AuthError> {
        if let Some(endpoints) = &*self.endpoints.read().expect("endpoints lock poisoned") {
            return Ok(endpoints.clone());
        }
        let url = format!("{}/.well-known/openid-configuration", self.issuer);
        let endpoints: Endpoints = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|error| AuthError::Idp(format!("discovery {url}: {error}")))?
            .error_for_status()
            .map_err(|error| AuthError::Idp(format!("discovery {url}: {error}")))?
            .json()
            .await
            .map_err(|error| AuthError::Idp(format!("discovery {url}: {error}")))?;
        tracing::debug!(issuer = %self.issuer, "auth oidc: discovery fetched and cached");
        *self.endpoints.write().expect("endpoints lock poisoned") = Some(endpoints.clone());
        Ok(endpoints)
    }

    async fn jwks(&self) -> Result<HashMap<Option<String>, DecodingKey>, AuthError> {
        if let Some(keys) = &*self.jwks.read().expect("jwks lock poisoned") {
            return Ok(keys.clone());
        }
        self.refresh_jwks().await
    }

    /// Fetch the JWKS and rebuild the kid -> key map; called again when a
    /// token names an unknown kid.
    pub async fn refresh_jwks(&self) -> Result<HashMap<Option<String>, DecodingKey>, AuthError> {
        let endpoints = self.endpoints().await?;
        tracing::debug!(jwks_uri = %endpoints.jwks_uri, "auth oidc: refreshing JWKS");
        let jwks: Jwks = self
            .http
            .get(&endpoints.jwks_uri)
            .send()
            .await
            .map_err(|error| AuthError::Idp(format!("jwks: {error}")))?
            .error_for_status()
            .map_err(|error| AuthError::Idp(format!("jwks: {error}")))?
            .json()
            .await
            .map_err(|error| AuthError::Idp(format!("jwks: {error}")))?;
        let mut keys = HashMap::new();
        for jwk in jwks.keys {
            if jwk.kty != "RSA" {
                continue;
            }
            let key = DecodingKey::from_rsa_components(&jwk.n, &jwk.e).map_err(|error| {
                AuthError::Idp(format!(
                    "jwk {}: {error}",
                    jwk.kid.as_deref().unwrap_or("?")
                ))
            })?;
            keys.insert(jwk.kid.clone(), key);
        }
        *self.jwks.write().expect("jwks lock poisoned") = Some(keys.clone());
        Ok(keys)
    }

    /// Local RS256 validation of an id token (ADR-0108): signature against
    /// the JWKS, issuer, audience = web client id, expiry, and the nonce from
    /// the login round-trip.
    pub async fn validate_id_token(
        &self,
        id_token: &str,
        nonce: &str,
    ) -> Result<IdTokenClaims, AuthError> {
        let claims = self
            .validate_jwt(id_token, std::slice::from_ref(&self.client_id), Some(nonce))
            .await?;
        // The nonce binds the id token to this login round-trip (jsonwebtoken
        // 10 no longer validates it itself).
        if claims.nonce.as_deref() != Some(nonce) {
            return Err(AuthError::Idp("id token nonce mismatch".to_string()));
        }
        Ok(claims)
    }

    /// Local RS256 validation of a bearer JWT (M3-2): signature against the
    /// JWKS, issuer, expiry, and one of the allowed audiences.
    pub async fn validate_access_token(
        &self,
        token: &str,
        allowed_audiences: &[String],
    ) -> Result<IdTokenClaims, AuthError> {
        self.validate_jwt(token, allowed_audiences, None).await
    }

    async fn validate_jwt(
        &self,
        token: &str,
        audiences: &[String],
        nonce: Option<&str>,
    ) -> Result<IdTokenClaims, AuthError> {
        let header = jsonwebtoken::decode_header(token)
            .map_err(|error| AuthError::Idp(format!("id token header: {error}")))?;
        if header.alg != Algorithm::RS256 {
            return Err(AuthError::Idp(format!(
                "id token alg {:?}, RS256 required",
                header.alg
            )));
        }
        // Unknown kid triggers one JWKS refresh: the IdP may have rotated.
        let key = self.pick_key(&header.kid).await?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(audiences);
        validation.leeway = 60;
        let data = decode::<IdTokenClaims>(token, &key, &validation)
            .map_err(|error| AuthError::Idp(format!("token validation: {error}")))?;
        if let Some(expected) = nonce
            && data.claims.nonce.as_deref() != Some(expected)
        {
            return Err(AuthError::Idp("token nonce mismatch".to_string()));
        }
        Ok(data.claims)
    }

    async fn pick_key(&self, kid: &Option<String>) -> Result<DecodingKey, AuthError> {
        let keys = self.jwks().await?;
        if let Some(key) = keys.get(kid) {
            return Ok(key.clone());
        }
        let refreshed = self.refresh_jwks().await?;
        refreshed
            .get(kid)
            .cloned()
            .ok_or_else(|| AuthError::Idp(format!("no JWKS key for kid {kid:?}")))
    }

    /// Exchange an authorization code at the token endpoint (PKCE verifier).
    pub async fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenResponse, AuthError> {
        let endpoints = self.endpoints().await?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", &self.client_id),
            ("client_secret", &self.client_secret),
            ("code_verifier", code_verifier),
        ];
        self.http
            .post(&endpoints.token_endpoint)
            .form(&form)
            .send()
            .await
            .map_err(|error| AuthError::Idp(format!("token exchange: {error}")))?
            .error_for_status()
            .map_err(|error| AuthError::Idp(format!("token exchange: {error}")))?
            .json()
            .await
            .map_err(|error| AuthError::Idp(format!("token exchange: {error}")))
    }

    /// PAT introspection (M3-2): is this bearer token active, and for whom.
    pub async fn introspect(&self, token: &str) -> Result<Introspection, AuthError> {
        let endpoints = self.endpoints().await?;
        let introspection_endpoint = endpoints
            .introspection_endpoint
            .ok_or_else(|| AuthError::Idp("no introspection endpoint".to_string()))?;
        let form = [
            ("token", token),
            ("client_id", &self.client_id),
            ("client_secret", &self.client_secret),
        ];
        self.http
            .post(&introspection_endpoint)
            .form(&form)
            .send()
            .await
            .map_err(|error| AuthError::Idp(format!("introspection: {error}")))?
            .error_for_status()
            .map_err(|error| AuthError::Idp(format!("introspection: {error}")))?
            .json()
            .await
            .map_err(|error| AuthError::Idp(format!("introspection: {error}")))
    }

    /// Revoke a token at the revocation endpoint (logout).
    pub async fn revoke(&self, token: &str) -> Result<(), AuthError> {
        let endpoints = self.endpoints().await?;
        let Some(revocation_endpoint) = endpoints.revocation_endpoint else {
            return Ok(());
        };
        let form = [
            ("token", token),
            ("client_id", &self.client_id),
            ("client_secret", &self.client_secret),
        ];
        self.http
            .post(&revocation_endpoint)
            .form(&form)
            .send()
            .await
            .map_err(|error| AuthError::Idp(format!("revocation: {error}")))?
            .error_for_status()
            .map_err(|error| AuthError::Idp(format!("revocation: {error}")))?;
        Ok(())
    }

    /// The RP-initiated logout URL (end_session) with the id token hint.
    pub async fn end_session_url(&self, id_token: &str) -> Result<Option<String>, AuthError> {
        let endpoints = self.endpoints().await?;
        Ok(endpoints.end_session_endpoint.map(|endpoint| {
            format!(
                "{endpoint}?id_token_hint={}&post_logout_redirect_uri={}",
                urlencoding_encode(id_token),
                urlencoding_encode("https://lisage.linard.fr/")
            )
        }))
    }
}

fn urlencoding_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// PKCE S256 code challenge for a verifier (ADR-0108).
pub fn pkce_challenge(verifier: &str) -> String {
    use sha2::{Digest, Sha256};
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_s256_base64url_of_the_verifier() {
        // RFC 7636 appendix B test vector.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
