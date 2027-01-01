use reqwest::header::HeaderValue;
use std::sync::Mutex;

use anyhow::{Context, anyhow};
use reqwest::StatusCode;
use reqwest::cookie::{CookieStore, Jar};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;
use url::Url;

use super::callbacks::{
    AuthChainResponse, Callback, InProgressAuth, confirmation_option_index, default_choice,
    find_by_id, find_by_type, find_pow_script,
};
use crate::credentials::UsernamePasswordCredentials;
use crate::prompt::Secret;
use crate::sources::{Login, SourceError, check_session, request_error};

const LOGIN_HOST: &str = "login.o2online.de";
const AUTHENTICATE_URL: &str = "https://login.o2online.de/signin/json/realms/root/realms/o2/authenticate?goto=https%3A%2F%2Fwww.o2online.de%2Fmein-o2%2F";
const PORTAL_AUTHENTICATE_URL: &str = "https://www.o2online.de/vt-login/authenticate/";
const OAUTH_CLIENT_ID: &str = "U-469-b2c_portal_care";
const CIAM_COOKIE_NAME: &str = "ciamsessionid";
const DEVICE_JWT_COOKIE_NAME: &str = "device-jwt-c";

use super::pow;

const STAGE_LOGIN: &str = "stage-loginLegacy";
const STAGE_PASSWORD: &str = "stage-passwordInput";
const STAGE_MSISDN_CHOICE: &str = "stage-selectMSISDN1";
const SMS_STAGE_PREFIX: &str = "stage-smsLoginPage";

fn fill_common(callbacks: &mut [Callback]) -> anyhow::Result<()> {
    if let Some(script) = find_pow_script(callbacks) {
        let nonce = pow::solve(&script)?;

        if let Some(callback) = find_by_id(callbacks, "proofOfWorkNonce") {
            callback.set_input_value(Value::String(nonce));
        }
    }

    if let Some(callback) = find_by_id(callbacks, "_remember_od") {
        callback.set_input_value(Value::String("checked".to_string()));
    }

    Ok(())
}

fn fill_confirmation_by_name(
    callbacks: &mut [Callback],
    option: &str,
    stage: &str,
) -> anyhow::Result<()> {
    let confirm = find_by_type(callbacks, "ConfirmationCallback")
        .with_context(|| format!("o2: ConfirmationCallback missing in {stage}"))?;
    let index = confirmation_option_index(confirm, option).with_context(|| {
        format!(r#"o2: option "{option}" not found in {stage} ConfirmationCallback"#)
    })?;
    confirm.set_input_value(Value::Number(index.into()));
    Ok(())
}

fn fill_login(
    callbacks: &mut [Callback],
    credentials: &UsernamePasswordCredentials,
) -> anyhow::Result<()> {
    fill_common(callbacks)?;

    let name_callback = find_by_type(callbacks, "NameCallback")
        .context("Failed to find NameCallback in login stage")?;
    name_callback.set_input_value(Value::String(credentials.username.clone()));

    fill_confirmation_by_name(callbacks, "custom.o2.common.continue", STAGE_LOGIN)?;

    Ok(())
}

fn fill_password(
    callbacks: &mut [Callback],
    credentials: &UsernamePasswordCredentials,
) -> anyhow::Result<()> {
    fill_common(callbacks)?;

    let password_callback = find_by_type(callbacks, "PasswordCallback")
        .context("Failed to find PasswordCallback in password stage")?;
    password_callback.set_input_value(Value::String(
        credentials.password.expose_secret().to_string(),
    ));

    fill_confirmation_by_name(
        callbacks,
        "custom.o2.loginuserbasic.loginbtn",
        STAGE_PASSWORD,
    )?;

    Ok(())
}

fn fill_msisdn_choice(callbacks: &mut [Callback]) -> anyhow::Result<()> {
    if let Some(choice) = find_by_type(callbacks, "ChoiceCallback") {
        let default = default_choice(choice);
        choice.set_input_value(Value::Number(default.into()));
    }

    fill_confirmation_by_name(
        callbacks,
        "custom.o2.common.sendSMSNow",
        STAGE_MSISDN_CHOICE,
    )?;

    Ok(())
}

fn fill_sms(callbacks: &mut [Callback], code: &SecretString) -> anyhow::Result<()> {
    fill_common(callbacks)?;

    let name_callback = find_by_type(callbacks, "NameCallback")
        .context("Failed to find NameCallback in SMS stage")?;

    name_callback.set_input_value(Value::String(code.expose_secret().into()));

    fill_confirmation_by_name(callbacks, "custom.o2.common.verify", "stage-smsLoginPage")?;

    Ok(())
}

async fn fill_stage(
    response: &mut InProgressAuth,
    login: &Login<'_>,
    password_sent: &mut bool,
) -> Result<(), SourceError> {
    let stage = response.stage.as_deref().unwrap_or("");
    let callbacks = &mut response.callbacks;
    match stage {
        STAGE_LOGIN => fill_login(callbacks, login.credentials)?,
        STAGE_PASSWORD => {
            if *password_sent {
                return Err(SourceError::InvalidPassword);
            }
            fill_password(callbacks, login.credentials)?;
            *password_sent = true;
        }
        s if s == STAGE_MSISDN_CHOICE || s.starts_with(SMS_STAGE_PREFIX) => {
            let Some(user) = login.user else {
                return Err(SourceError::VerificationRequired);
            };
            if s == STAGE_MSISDN_CHOICE {
                fill_msisdn_choice(callbacks)?;
            } else {
                let account = login.account;
                let code = user.secret(Secret::SmsCode { account }).await?;
                fill_sms(callbacks, &code)?;
            }
        }
        _ => return Err(anyhow!("o2: unhandled authentication stage").into()),
    }
    Ok(())
}

fn auth_headers(builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    builder
        .header("accept", "application/json, text/javascript, */*; q=0.01")
        .header("accept-language", "en-US")
        .header("accept-api-version", "protocol=1.0,resource=2.1")
        .header("x-requested-with", "XMLHttpRequest")
        .header("x-username", "anonymous")
        .header("x-password", "anonymous")
        .header("x-nosession", "true")
        .header("content-type", "application/json")
}

async fn post_authenticate(
    client: &reqwest::Client,
    body: Option<&InProgressAuth>,
) -> Result<AuthChainResponse, SourceError> {
    let request = auth_headers(client.post(AUTHENTICATE_URL));

    let request = match body {
        Some(body) => request.json(body),
        None => request.body(""),
    };

    let response = request
        .send()
        .await
        .map_err(request_error("Failed to post o2 authenticate"))?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED
        && body.and_then(|b| b.stage.as_deref()) == Some(STAGE_PASSWORD)
    {
        return Err(SourceError::InvalidPassword);
    }
    if !status.is_success() {
        return Err(anyhow!("o2 authentication failed ({status})").into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(request_error("Failed to read o2 authentication response"))?;
    super::decode(&bytes, "Failed to decode o2 authentication response")
}

const MAX_AUTH_CHAIN_STEPS: usize = 12;

async fn walk_auth_chain(
    client: &reqwest::Client,
    login: &Login<'_>,
) -> Result<String, SourceError> {
    let mut response = post_authenticate(client, None).await?;
    let mut password_sent = false;
    for _ in 0..MAX_AUTH_CHAIN_STEPS {
        match response {
            AuthChainResponse::Final(result) => return Ok(result.token_id),
            AuthChainResponse::InProgress(mut step) => {
                fill_stage(&mut step, login, &mut password_sent).await?;
                response = post_authenticate(client, Some(&step)).await?;
            }
        }
    }
    Err(anyhow!("o2 authentication exceeded step limit").into())
}

async fn establish_portal_session(
    client: &reqwest::Client,
    jar: &Jar,
    token_id: &str,
) -> Result<(), SourceError> {
    let login_url =
        Url::parse(&format!("https://{LOGIN_HOST}/")).context("Failed to parse o2 login URL")?;

    jar.add_cookie_str(
        &format!("{CIAM_COOKIE_NAME}={token_id}; Path=/; Secure"),
        &login_url,
    );

    let response = client
        .get(PORTAL_AUTHENTICATE_URL)
        .header(
            "accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .query(&[("clientId", OAUTH_CLIENT_ID), ("target-app", "")])
        .send()
        .await
        .map_err(request_error("Failed to call o2 portal authenticate"))?;

    check_session(response.status(), "o2 portal authentication")
}

fn load_device_jwt(jar: &Jar, stored: Option<&SecretString>) -> anyhow::Result<()> {
    let Some(stored) = stored else {
        return Ok(());
    };
    let login_url =
        Url::parse(&format!("https://{LOGIN_HOST}/")).context("Failed to parse o2 login URL")?;
    jar.add_cookie_str(
        &format!(
            "{DEVICE_JWT_COOKIE_NAME}={}; Path=/; Secure",
            stored.expose_secret()
        ),
        &login_url,
    );

    Ok(())
}

// Record newly issued cookies as they arrive, including on redirects. A lookup
// at the login root can miss a narrower path or return the preloaded cookie.
#[derive(Default)]
pub(super) struct SessionCookies {
    jar: Jar,
    refreshed: Mutex<Option<SecretString>>,
}

impl CookieStore for SessionCookies {
    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        self.jar.cookies(url)
    }

    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        let trusted = url.scheme() == "https"
            && matches!(url.host_str(), Some(LOGIN_HOST | "www.o2online.de"));
        let mut headers = headers.inspect(|header| {
            if trusted
                && let Ok(raw) = header.to_str()
                && let Some((name, value)) =
                    raw.split(';').next().and_then(|pair| pair.split_once('='))
                && name.trim() == DEVICE_JWT_COOKIE_NAME
                && !value.trim().is_empty()
            {
                *self.refreshed.lock().unwrap() = Some(SecretString::from(value.trim().to_owned()));
            }
        });
        self.jar.set_cookies(&mut headers, url);
    }
}

pub(super) async fn authenticate(
    client: &reqwest::Client,
    cookies: &SessionCookies,
    login: Login<'_>,
) -> Result<Option<SecretString>, SourceError> {
    load_device_jwt(&cookies.jar, login.device)?;
    let token_id = walk_auth_chain(client, &login).await?;
    establish_portal_session(client, &cookies.jar, &token_id).await?;
    Ok(cookies.refreshed.lock().unwrap().take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn block_sms_before_request_and_reject_repeated_password_prompt() {
        let credentials = UsernamePasswordCredentials {
            username: "test".into(),
            password: SecretString::from("synthetic"),
        };
        let login = Login {
            account: "o2-work",
            credentials: &credentials,
            device: None,
            user: None,
        };
        let mut step = InProgressAuth {
            auth_id: String::new(),
            callbacks: vec![],
            stage: None,
        };
        let mut sent = true;
        for stage in [STAGE_MSISDN_CHOICE, SMS_STAGE_PREFIX] {
            step.stage = Some(stage.into());
            assert!(matches!(
                fill_stage(&mut step, &login, &mut sent).await,
                Err(SourceError::VerificationRequired)
            ));
        }
        step.stage = Some(STAGE_PASSWORD.into());
        assert!(matches!(
            fill_stage(&mut step, &login, &mut sent).await,
            Err(SourceError::InvalidPassword)
        ));
        step.stage = Some("sensitive-marker".into());
        let error = fill_stage(&mut step, &login, &mut sent).await.unwrap_err();
        assert!(!format!("{error:?}").contains("sensitive-marker"));
    }

    #[test]
    fn prefer_refreshed_device_even_when_cookie_scope_changes() {
        let cookies = SessionCookies::default();
        load_device_jwt(&cookies.jar, Some(&SecretString::from("old"))).unwrap();
        assert!(cookies.refreshed.lock().unwrap().is_none());
        let url = Url::parse(AUTHENTICATE_URL).unwrap();
        for header in [
            "device-jwt-c=first; Path=/; Secure",
            "device-jwt-c=new; Domain=.o2online.de; Path=/signin; Secure",
        ] {
            cookies.set_cookies(
                &mut std::iter::once(&HeaderValue::from_static(header)),
                &url,
            );
        }
        let other = Url::parse("https://example.org/").unwrap();
        cookies.set_cookies(
            &mut std::iter::once(&HeaderValue::from_static("device-jwt-c=other")),
            &other,
        );
        assert_eq!(
            cookies
                .refreshed
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .expose_secret(),
            "new"
        );
    }
}
