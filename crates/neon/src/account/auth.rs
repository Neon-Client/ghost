#![allow(clippy::result_large_err)]

use std::{
    sync::{
        Once,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use base64::Engine as _;
use serde_json::{Value, json};
use ureq::Agent;

use crate::account::{
    error::AuthError,
    heads,
    model::{Account, LoginKind, unix_seconds},
};

const CLIENT_ID: &str = "00000000402b5328";
const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const DEVICE_CODE_URL: &str = "https://login.live.com/oauth20_connect.srf";
const TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const SISU_LOGIN_URL: &str = "https://sisu.xboxlive.com/connect/XboxLive/?state=login&cobrandId=8058f65d-ce06-4c30-9559-473c9275a65d&tid=896928775&ru=https%3A%2F%2Fwww.minecraft.net%2Fen-us%2Flogin&aid=1142970254";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
}

struct StoredCookie {
    domain: String,
    include_subdomains: bool,
    name: String,
    value: String,
}

struct CookieJar {
    cookies: Vec<StoredCookie>,
}

impl CookieJar {
    fn with_live_cookies(header: &str) -> Self {
        let mut jar = Self {
            cookies: Vec::new(),
        };
        let header = header
            .trim()
            .strip_prefix("Cookie:")
            .or_else(|| header.trim().strip_prefix("cookie:"))
            .unwrap_or(header.trim());

        for part in header.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            let name = name.trim();

            if !name.is_empty() {
                jar.insert(
                    "live.com".to_owned(),
                    true,
                    name.to_owned(),
                    value.trim().to_owned(),
                );
            }
        }

        jar
    }

    fn store_set_cookie(&mut self, request_host: &str, header: &str) {
        let mut parts = header.split(';');

        let Some(pair) = parts.next() else {
            return;
        };
        let Some((name, value)) = pair.trim().split_once('=') else {
            return;
        };
        let name = name.trim();

        if name.is_empty() {
            return;
        }

        let request_host = request_host.to_ascii_lowercase();
        let mut domain = request_host.clone();
        let mut include_subdomains = false;
        let mut remove = false;

        for attribute in parts {
            let Some((key, raw)) = attribute.trim().split_once('=') else {
                continue;
            };
            let key = key.trim();
            let raw = raw.trim();

            if key.eq_ignore_ascii_case("domain") {
                let candidate = raw.trim_start_matches('.').to_ascii_lowercase();

                if !candidate.is_empty() && domain_matches(&request_host, &candidate, true) {
                    domain = candidate;
                    include_subdomains = true;
                }
            } else if (key.eq_ignore_ascii_case("max-age")
                && raw.parse::<i64>().is_ok_and(|seconds| seconds <= 0))
                || (key.eq_ignore_ascii_case("expires") && raw.contains("1970"))
            {
                remove = true;
            }
        }

        if remove {
            self.cookies
                .retain(|cookie| !(cookie.name == name && cookie.domain == domain));
        } else {
            self.insert(
                domain,
                include_subdomains,
                name.to_owned(),
                value.trim().to_owned(),
            );
        }
    }

    fn insert(&mut self, domain: String, include_subdomains: bool, name: String, value: String) {
        self.cookies.retain(|cookie| {
            !(cookie.name == name
                && (cookie.domain == domain
                    || (cookie.include_subdomains
                        && domain_matches(&domain, &cookie.domain, true))))
        });
        self.cookies.push(StoredCookie {
            domain,
            include_subdomains,
            name,
            value,
        });
    }

    fn header_for(&self, host: &str) -> Option<String> {
        let host = host.to_ascii_lowercase();
        let pairs: Vec<String> = self
            .cookies
            .iter()
            .filter(|cookie| domain_matches(&host, &cookie.domain, cookie.include_subdomains))
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect();

        (!pairs.is_empty()).then(|| pairs.join("; "))
    }
}

pub(super) fn http_agent() -> Agent {
    agent()
}

fn agent() -> Agent {
    static PROVIDER: Once = Once::new();

    PROVIDER.call_once(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });

    let config = Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent("neon/0.1")
        .timeout_global(Some(Duration::from_secs(30)))
        .build();

    Agent::new_with_config(config)
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());

    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }

            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }

    out
}

fn post_form(
    agent: &Agent,
    url: &str,
    stage: &'static str,
    body: String,
) -> Result<(u16, Value), AuthError> {
    let mut response = agent
        .post(url)
        .content_type("application/x-www-form-urlencoded")
        .send(body)
        .map_err(|source| AuthError::Http {
            stage,
            source: Box::new(source),
        })?;

    let code = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|source| AuthError::Body {
            stage,
            source: Box::new(source),
        })?;

    Ok((code, parse_reply(stage, code, &text)?))
}

fn post_json(
    agent: &Agent,
    url: &str,
    stage: &'static str,
    payload: &Value,
) -> Result<(u16, Value), AuthError> {
    let mut response = agent
        .post(url)
        .content_type("application/json")
        .header("Accept", "application/json")
        .send(payload.to_string())
        .map_err(|source| AuthError::Http {
            stage,
            source: Box::new(source),
        })?;

    let code = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|source| AuthError::Body {
            stage,
            source: Box::new(source),
        })?;

    Ok((code, parse_reply(stage, code, &text)?))
}

fn parse_reply(stage: &'static str, code: u16, text: &str) -> Result<Value, AuthError> {
    match serde_json::from_str(text) {
        Ok(value) => Ok(value),
        Err(_) if code != 200 => Ok(Value::Null),
        Err(source) => Err(AuthError::Json { stage, source }),
    }
}

fn unexpected(stage: &'static str, code: u16) -> AuthError {
    if code == 429 {
        AuthError::RateLimited { stage }
    } else {
        AuthError::Status { stage, code }
    }
}

fn field<'a>(
    value: &'a Value,
    stage: &'static str,
    name: &'static str,
) -> Result<&'a str, AuthError> {
    value[name]
        .as_str()
        .ok_or(AuthError::MissingField { stage, field: name })
}

pub fn run_microsoft(
    on_code: &dyn Fn(DeviceCode),
    cancel: &AtomicBool,
) -> Result<Account, AuthError> {
    let agent = agent();

    let (code, start) = post_form(
        &agent,
        DEVICE_CODE_URL,
        "device code",
        format!(
            "client_id={}&scope={}&response_type=device_code",
            encode(CLIENT_ID),
            encode(SCOPE)
        ),
    )?;

    if code != 200 {
        return Err(unexpected("device code", code));
    }

    let device_code = field(&start, "device code", "device_code")?.to_owned();
    let mut interval = start["interval"].as_u64().unwrap_or(5).max(1);
    let expires_in = start["expires_in"].as_u64().unwrap_or(900);

    on_code(DeviceCode {
        user_code: field(&start, "device code", "user_code")?.to_owned(),
        verification_uri: field(&start, "device code", "verification_uri")?.to_owned(),
    });

    let deadline = Instant::now() + Duration::from_secs(expires_in);
    let token_body = format!(
        "grant_type={}&client_id={}&device_code={}",
        encode("urn:ietf:params:oauth:grant-type:device_code"),
        encode(CLIENT_ID),
        encode(&device_code),
    );

    let tokens = loop {
        for _ in 0..interval {
            if cancel.load(Ordering::SeqCst) {
                return Err(AuthError::Cancelled);
            }

            thread::sleep(Duration::from_secs(1));
        }

        if Instant::now() >= deadline {
            return Err(AuthError::DeviceExpired);
        }

        let (code, body) = match post_form(&agent, TOKEN_URL, "token", token_body.clone()) {
            Ok(reply) => reply,
            Err(AuthError::Http { .. }) => continue,
            Err(error) => return Err(error),
        };

        if code == 200 {
            break body;
        }

        match body["error"].as_str() {
            Some("authorization_pending") => continue,

            Some("slow_down") => {
                interval += 5;
                continue;
            }

            Some("authorization_declined" | "access_denied") => {
                return Err(AuthError::DeviceDeclined);
            }

            Some("expired_token") => return Err(AuthError::DeviceExpired),
            _ => return Err(unexpected("token", code)),
        }
    };

    finish_with_tokens(&agent, &tokens, cancel)
}

pub fn refresh(refresh_token: &str, cancel: &AtomicBool) -> Result<Account, AuthError> {
    let agent = agent();

    let (code, tokens) = post_form(
        &agent,
        TOKEN_URL,
        "token",
        format!(
            "grant_type=refresh_token&client_id={}&scope={}&refresh_token={}",
            encode(CLIENT_ID),
            encode(SCOPE),
            encode(refresh_token),
        ),
    )?;

    if tokens["error"].as_str() == Some("invalid_grant") {
        return Err(AuthError::RefreshRejected);
    }

    if code != 200 {
        return Err(unexpected("token", code));
    }

    finish_with_tokens(&agent, &tokens, cancel)
}

fn finish_with_tokens(
    agent: &Agent,
    tokens: &Value,
    cancel: &AtomicBool,
) -> Result<Account, AuthError> {
    let ticket = field(tokens, "token", "access_token")?;
    let refresh_token = tokens["refresh_token"]
        .as_str()
        .unwrap_or_default()
        .to_owned();

    finish(agent, ticket, refresh_token, LoginKind::Microsoft, cancel)
}

pub fn run_cookie(cookies: &str, cancel: &AtomicBool) -> Result<Account, AuthError> {
    let agent = agent();
    let (user_hash, xsts_token) = resolve_sisu_cookie(&agent, SISU_LOGIN_URL, cookies, cancel)?;

    finish_minecraft(
        &agent,
        &user_hash,
        &xsts_token,
        String::new(),
        LoginKind::Cookie,
        cancel,
    )
}

fn resolve_sisu_cookie(
    agent: &Agent,
    start_url: &str,
    cookies: &str,
    cancel: &AtomicBool,
) -> Result<(String, String), AuthError> {
    const MAX_REDIRECTS: usize = 10;

    let mut jar = CookieJar::with_live_cookies(cookies);
    let mut current = start_url.to_owned();

    for _ in 0..MAX_REDIRECTS {
        if cancel.load(Ordering::SeqCst) {
            return Err(AuthError::Cancelled);
        }

        let request_url = current.split('#').next().unwrap_or(&current);
        let host = url_host(request_url).ok_or(AuthError::CookieRejected)?;
        let mut request = agent
            .get(request_url)
            .header(
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header("Accept-Language", "en-US,en;q=0.9");

        if let Some(cookie_header) = jar.header_for(host) {
            request = request.header("Cookie", &cookie_header);
        }

        let response = request.call().map_err(|source| AuthError::Http {
            stage: "cookie authorize",
            source: Box::new(source),
        })?;

        for header in response.headers().get_all("set-cookie") {
            if let Ok(value) = header.to_str() {
                jar.store_set_cookie(host, value);
            }
        }

        let status = response.status().as_u16();

        if status == 429 {
            return Err(AuthError::RateLimited {
                stage: "cookie authorize",
            });
        }

        if !(300..400).contains(&status) {
            log::debug!("Cookie authorize stopped at {host} with status {status}");

            return Err(AuthError::CookieRejected);
        }

        let location = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .ok_or(AuthError::CookieRejected)?;
        let next = resolve_redirect(request_url, location);

        if let Some(encoded) = url_param(&next, "accessToken") {
            return parse_sisu_tokens(&encoded);
        }

        if url_host(&next).is_some_and(|next_host| domain_matches(next_host, "minecraft.net", true))
        {
            return Err(AuthError::CookieRejected);
        }

        current = next;
    }

    Err(AuthError::CookieRejected)
}

fn parse_sisu_tokens(encoded: &str) -> Result<(String, String), AuthError> {
    const MINECRAFT_RELYING_PARTY: &str = "rp://api.minecraftservices.com";

    let normalized = encoded.replace('-', "+").replace('_', "/");
    let trimmed = normalized.trim().trim_end_matches('=');
    let decoded = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(trimmed)
        .map_err(|_| AuthError::CookieRejected)?;
    let entries: Value = serde_json::from_slice(&decoded).map_err(|source| AuthError::Json {
        stage: "Xbox security",
        source,
    })?;

    let entry = entries
        .as_array()
        .and_then(|items| {
            items.iter().find(|item| {
                item["Item1"]
                    .as_str()
                    .is_some_and(|rp| rp.trim_end_matches('/') == MINECRAFT_RELYING_PARTY)
            })
        })
        .ok_or(AuthError::CookieRejected)?;

    let token_data = &entry["Item2"];
    let xsts_token = field(token_data, "Xbox security", "Token")?.to_owned();
    let user_hash = token_data["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .ok_or(AuthError::MissingField {
            stage: "Xbox security",
            field: "uhs",
        })?
        .to_owned();

    Ok((user_hash, xsts_token))
}

fn finish(
    agent: &Agent,
    ticket: &str,
    refresh_token: String,
    kind: LoginKind,
    cancel: &AtomicBool,
) -> Result<Account, AuthError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(AuthError::Cancelled);
    }

    let (code, xbl) = post_json(
        agent,
        XBL_URL,
        "Xbox Live",
        &json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("t={ticket}"),
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        }),
    )?;

    if code != 200 {
        return Err(unexpected("Xbox Live", code));
    }

    let xbl_token = field(&xbl, "Xbox Live", "Token")?.to_owned();

    if cancel.load(Ordering::SeqCst) {
        return Err(AuthError::Cancelled);
    }

    let (code, xsts) = post_json(
        agent,
        XSTS_URL,
        "Xbox security",
        &json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        }),
    )?;

    if code == 401 {
        return match xsts["XErr"].as_u64() {
            Some(2_148_916_233) => Err(AuthError::NoXboxAccount),
            Some(2_148_916_235) => Err(AuthError::XboxUnavailable),
            Some(2_148_916_236..=2_148_916_238) => Err(AuthError::AgeRestricted),
            _ => Err(unexpected("Xbox security", code)),
        };
    }

    if code != 200 {
        return Err(unexpected("Xbox security", code));
    }

    let xsts_token = field(&xsts, "Xbox security", "Token")?.to_owned();
    let user_hash = xsts["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .ok_or(AuthError::MissingField {
            stage: "Xbox security",
            field: "uhs",
        })?
        .to_owned();

    finish_minecraft(agent, &user_hash, &xsts_token, refresh_token, kind, cancel)
}

fn finish_minecraft(
    agent: &Agent,
    user_hash: &str,
    xsts_token: &str,
    refresh_token: String,
    kind: LoginKind,
    cancel: &AtomicBool,
) -> Result<Account, AuthError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(AuthError::Cancelled);
    }

    let (code, login) = post_json(
        agent,
        MC_LOGIN_URL,
        "Minecraft login",
        &json!({ "identityToken": format!("XBL3.0 x={user_hash};{xsts_token}") }),
    )?;

    if code != 200 {
        return Err(unexpected("Minecraft login", code));
    }

    let mc_token = field(&login, "Minecraft login", "access_token")?.to_owned();
    let lifetime = login["expires_in"].as_u64().unwrap_or_default();
    let expires_at = unix_seconds() + lifetime;

    if cancel.load(Ordering::SeqCst) {
        return Err(AuthError::Cancelled);
    }

    let mut profile = agent
        .get(MC_PROFILE_URL)
        .header("Authorization", format!("Bearer {mc_token}"))
        .call()
        .map_err(|source| AuthError::Http {
            stage: "profile",
            source: Box::new(source),
        })?;

    let profile_code = profile.status().as_u16();
    let profile_text = profile
        .body_mut()
        .read_to_string()
        .map_err(|source| AuthError::Body {
            stage: "profile",
            source: Box::new(source),
        })?;

    if profile_code == 404 {
        return Err(AuthError::NoMinecraft);
    }

    if profile_code != 200 {
        return Err(unexpected("profile", profile_code));
    }

    let profile: Value = serde_json::from_str(&profile_text).map_err(|source| AuthError::Json {
        stage: "profile",
        source,
    })?;

    let uuid = field(&profile, "profile", "id")?.to_owned();

    if let Some(skin_url) = active_skin_url(&profile) {
        heads::prefetch_url(&uuid, skin_url);
    }

    Ok(Account {
        id: 0,
        name: field(&profile, "profile", "name")?.to_owned(),
        uuid,
        kind,
        online: true,
        access_token: mc_token,
        refresh_token,
        expires_at,
        needs_reauth: false,
    })
}

fn active_skin_url(profile: &Value) -> Option<String> {
    let skins = profile["skins"].as_array()?;

    skins
        .iter()
        .find(|skin| skin["state"].as_str() == Some("ACTIVE"))
        .or_else(|| skins.first())
        .and_then(|skin| skin["url"].as_str())
        .map(str::to_owned)
}

fn domain_matches(host: &str, domain: &str, include_subdomains: bool) -> bool {
    let host = host.to_ascii_lowercase();
    let domain = domain.to_ascii_lowercase();

    if host == domain {
        return true;
    }

    include_subdomains
        && host.len() > domain.len()
        && host.ends_with(&domain)
        && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
}

fn url_host(url: &str) -> Option<&str> {
    let after_scheme = url.split_once("://")?.1;
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, rest)| rest);
    let host = host_port.split(':').next()?;

    (!host.is_empty()).then_some(host)
}

fn resolve_redirect(base: &str, location: &str) -> String {
    let location = location.trim().replace(' ', "%20");

    if location.starts_with("https://") || location.starts_with("http://") {
        return location;
    }

    let Some((scheme, rest)) = base.split_once("://") else {
        return location;
    };

    if location.starts_with("//") {
        return format!("{scheme}:{location}");
    }

    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);

    if location.starts_with('/') {
        return format!("{scheme}://{authority}{location}");
    }

    let path_base = base.split(['?', '#']).next().unwrap_or(base);
    let prefix = match path_base.rfind('/') {
        Some(index) if index > scheme.len() + 2 => &path_base[..=index],
        _ => return format!("{scheme}://{authority}/{location}"),
    };

    format!("{prefix}{location}")
}

fn url_param(url: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");

    url.split(['#', '&', '?'])
        .find_map(|part| part.strip_prefix(&prefix))
        .map(decode)
        .filter(|value| !value.is_empty())
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
                let byte = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok());

                match byte {
                    Some(byte) => {
                        out.push(byte);
                        index += 3;
                    }

                    None => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }

            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}
