use anyhow::{Context, anyhow};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::StatusCode;
use secrecy::{ExposeSecret, SecretString};
use serde::Serialize;
use sha2::{Digest, Sha256};
use url::Url;

use crate::credentials::UsernamePasswordCredentials;
use crate::sources::{SourceError, check_session, request_error};

use super::schemas::TokenResponse;

const CLIENT_ID: &str = "b0595a44-0726-11ec-9011-9457a55a403c";
const REDIRECT_URI: &str = "https://www.vodafone.de/meinvodafone/services/";
const SCOPE: &str = "openid profile webseal user-groups user-accounts validate-token update-email-username account user-data user-subscriptions";
const SESSION_START_URL: &str = "https://www.vodafone.de/mint/rest/v60/session/start";
const AUTHORIZE_URL: &str = "https://www.vodafone.de/mint/oidc/authorize";
const TOKEN_URL: &str = "https://www.vodafone.de/mint/oidc/token";

struct PkcePair {
    verifier: String,
    challenge: String,
}

fn generate_pkce_pair() -> PkcePair {
    let verifier_bytes: [u8; 32] = rand::random();
    let verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let challenge_bytes = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(challenge_bytes);

    PkcePair {
        verifier,
        challenge,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionStartBody<'a> {
    authn_identifier: &'a str,
    credential: &'a str,
}

async fn start_session(
    client: &reqwest::Client,
    credentials: &UsernamePasswordCredentials,
) -> Result<(), SourceError> {
    let body = SessionStartBody {
        authn_identifier: &credentials.username,
        credential: credentials.password.expose_secret(),
    };

    let response = client
        .post(SESSION_START_URL)
        .json(&body)
        .send()
        .await
        .map_err(request_error("Failed to post vodafone session/start"))?;

    session_start_status(response.status())
}

fn session_start_status(status: StatusCode) -> Result<(), SourceError> {
    // Only the password submission can signal password rejection.
    if status == StatusCode::UNAUTHORIZED {
        return Err(SourceError::InvalidPassword);
    }
    if !status.is_success() {
        return Err(anyhow!("vodafone session/start failed ({status})").into());
    }
    Ok(())
}

async fn request_authorization_code(
    client: &reqwest::Client,
    challenge: &str,
) -> Result<String, SourceError> {
    let response = client
        .get(AUTHORIZE_URL)
        .query(&[
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("scope", SCOPE),
            ("redirect_uri", REDIRECT_URI),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "none"),
        ])
        .send()
        .await
        .map_err(request_error("Failed to call vodafone authorize endpoint"))?;

    let status = response.status();

    if !status.is_redirection() {
        check_session(status, "vodafone authorize")?;
        return Err(anyhow!("vodafone authorize did not redirect").into());
    }

    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .context("Failed to find Location header on authorize 302")?
        .to_str()
        .context("Failed to parse Location header as ASCII")?;

    let redirected = Url::parse(location).context("Failed to parse authorize Location URL")?;

    if let Some((_, error)) = redirected.query_pairs().find(|(k, _)| k == "error") {
        let error = error.into_owned();

        if error == "login_required" || error == "access_denied" {
            return Err(SourceError::InvalidSession);
        }
        if error == "interaction_required" {
            return Err(SourceError::VerificationRequired);
        }
        return Err(anyhow!("vodafone authorization failed").into());
    }

    let code = redirected
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, value)| value.into_owned())
        .context("Failed to find 'code' parameter on authorize redirect")?;

    Ok(code)
}

async fn exchange_code(
    client: &reqwest::Client,
    code: &str,
    verifier: &str,
) -> Result<SecretString, SourceError> {
    let response = client
        .post(TOKEN_URL)
        .query(&[
            ("client_id", CLIENT_ID),
            ("grant_type", "authorization_code"),
            ("redirect_uri", REDIRECT_URI),
            ("code", code),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(request_error("Failed to post vodafone token exchange"))?;

    check_session(response.status(), "vodafone token exchange")?;
    let parsed: TokenResponse = response
        .json()
        .await
        .map_err(request_error("Failed to decode vodafone token response"))?;
    Ok(SecretString::from(parsed.access_token))
}

pub async fn authenticate(
    client: &reqwest::Client,
    credentials: &UsernamePasswordCredentials,
) -> Result<SecretString, SourceError> {
    let pkce = generate_pkce_pair();
    start_session(client, credentials).await?;
    let code = request_authorization_code(client, &pkce.challenge).await?;
    let access_token = exchange_code(client, &code, &pkce.verifier).await?;
    Ok(access_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_rejections_by_login_phase() {
        assert!(matches!(
            session_start_status(StatusCode::UNAUTHORIZED),
            Err(SourceError::InvalidPassword)
        ));
        assert!(matches!(
            session_start_status(StatusCode::FORBIDDEN),
            Err(SourceError::Other(_))
        ));
        for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN] {
            assert!(matches!(
                check_session(status, "test"),
                Err(SourceError::InvalidSession)
            ));
        }
    }
}
