use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crossterm::style::Color;
use md5::{Digest as Md5Digest, Md5};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

use crate::profiles::{Account, AccountKind, now_unix};
use crate::ui;

pub fn offline_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{username}").as_bytes());
    let result: [u8; 16] = hasher.finalize().into();
    uuid::Builder::from_md5_bytes(result)
        .into_uuid()
        .simple()
        .to_string()
}

pub fn sign_in_offline(username: &str) -> Account {
    let clean = username.trim().to_string();
    let uuid = offline_uuid(&clean);
    Account {
        id: format!("offline:{}", clean.to_ascii_lowercase()),
        username: clean,
        uuid,
        kind: AccountKind::Offline,
    }
}

#[derive(Debug, Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Deserialize)]
struct MsTokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XblResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XblDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XblDisplayClaims {
    xui: Vec<XblXui>,
}

#[derive(Debug, Deserialize)]
struct XblXui {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct XstsErrorResponse {
    #[serde(rename = "XErr")]
    x_err: Option<u64>,
    #[serde(rename = "Message")]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct McLoginResponse {
    access_token: String,
    expires_in: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
}

pub async fn sign_in_microsoft(
    client: &reqwest::Client,
    client_id: &str,
    accent: Color,
) -> Result<Account, String> {
    let device_res = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[
            ("client_id", client_id),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| format!("Microsoft device code request failed: {e}"))?;

    if !device_res.status().is_success() {
        let status = device_res.status();
        let body = device_res.text().await.unwrap_or_default();
        return Err(format!("Microsoft OAuth returned {status}: {body}"));
    }

    let dc: DeviceCodeResponse = device_res
        .json()
        .await
        .map_err(|e| format!("Invalid Microsoft device code JSON: {e}"))?;

    println!();
    ui::println_accent(accent, "Microsoft Account Authentication (Device Code Flow)");
    println!("  1. Open URL : {}", dc.verification_uri);
    print!("  2. Enter code: ");
    ui::println_accent(accent, &dc.user_code);
    ui::println_dim("Waiting for browser confirmation...");

    let start = now_unix();
    let mut interval = dc.interval.max(3);

    let (ms_access, ms_refresh) = loop {
        if now_unix().saturating_sub(start) >= dc.expires_in {
            return Err("Device code expired before sign-in was completed.".to_string());
        }
        tokio::time::sleep(Duration::from_secs(interval)).await;

        let token_res = client
            .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", dc.device_code.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("Microsoft token poll error: {e}"))?;

        let payload: MsTokenResponse = token_res
            .json()
            .await
            .map_err(|e| format!("Invalid Microsoft token response: {e}"))?;

        if let Some(access) = payload.access_token {
            break (access, payload.refresh_token);
        }

        match payload.error.as_deref() {
            Some("authorization_pending") => continue,
            Some("slow_down") => {
                interval += 5;
                continue;
            }
            Some("expired_token") => {
                return Err("Microsoft device code expired.".to_string());
            }
            Some("authorization_declined") => {
                return Err("Microsoft sign-in was cancelled/declined.".to_string());
            }
            Some(other) => {
                let desc = payload.error_description.unwrap_or_default();
                return Err(format!("Microsoft OAuth error ({other}): {desc}"));
            }
            None => return Err("Unexpected empty response from Microsoft OAuth.".to_string()),
        }
    };

    complete_microsoft_chain(client, &ms_access, ms_refresh).await
}

pub async fn refresh_microsoft_if_needed(
    client: &reqwest::Client,
    client_id: &str,
    account: &mut Account,
) -> Result<bool, String> {
    let (refresh_token, expires_at) = match &account.kind {
        AccountKind::Microsoft {
            refresh_token,
            expires_at_unix,
            ..
        } => (refresh_token.clone(), *expires_at_unix),
        _ => return Ok(false),
    };

    if now_unix() + 180 < expires_at {
        return Ok(false);
    }

    let rt = refresh_token.ok_or_else(|| {
        "Microsoft session expired and no refresh token is available. Please run /auth again."
            .to_string()
    })?;

    let token_res = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", rt.as_str()),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| format!("Microsoft token refresh failed: {e}"))?;

    if !token_res.status().is_success() {
        let body = token_res.text().await.unwrap_or_default();
        return Err(format!(
            "Failed to refresh Microsoft session ({body}). Please re-authenticate with /auth."
        ));
    }

    let payload: MsTokenResponse = token_res
        .json()
        .await
        .map_err(|e| format!("Invalid Microsoft refresh response: {e}"))?;
    let ms_access = payload
        .access_token
        .ok_or_else(|| "Microsoft refresh did not return an access_token".to_string())?;
    let new_refresh = payload.refresh_token.or(Some(rt));

    let updated = complete_microsoft_chain(client, &ms_access, new_refresh).await?;
    *account = updated;
    Ok(true)
}

async fn complete_microsoft_chain(
    client: &reqwest::Client,
    ms_access_token: &str,
    ms_refresh_token: Option<String>,
) -> Result<Account, String> {
    // 1. Xbox Live
    let xbl_body = serde_json::json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={ms_access_token}")
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });

    let xbl_res = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .header("Accept", "application/json")
        .json(&xbl_body)
        .send()
        .await
        .map_err(|e| format!("Xbox Live auth failed: {e}"))?;

    if !xbl_res.status().is_success() {
        let status = xbl_res.status();
        let txt = xbl_res.text().await.unwrap_or_default();
        return Err(format!("Xbox Live error {status}: {txt}"));
    }

    let xbl: XblResponse = xbl_res
        .json()
        .await
        .map_err(|e| format!("Failed to parse Xbox Live JSON: {e}"))?;
    let uhs = xbl
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .ok_or_else(|| "Xbox Live response missing user hash (uhs)".to_string())?;

    // 2. XSTS
    let xsts_body = serde_json::json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl.token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });

    let xsts_res = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .header("Accept", "application/json")
        .json(&xsts_body)
        .send()
        .await
        .map_err(|e| format!("XSTS auth failed: {e}"))?;

    if !xsts_res.status().is_success() {
        let status = xsts_res.status();
        let raw = xsts_res.text().await.unwrap_or_default();
        if let Ok(err_json) = serde_json::from_str::<XstsErrorResponse>(&raw) {
            let hint = match err_json.x_err {
                Some(2148916233) => {
                    "This Microsoft account does not have an Xbox profile. Sign in on xbox.com first."
                }
                Some(2148916235) => "Xbox Live is unavailable in your country/region.",
                Some(2148916236) | Some(2148916237) => {
                    "Adult verification required on Xbox account."
                }
                Some(2148916238) => {
                    "Child account requires parental consent in a Microsoft Family group."
                }
                _ => err_json.message.as_deref().unwrap_or("Unknown XSTS error"),
            };
            return Err(format!("XSTS authorization failed ({status}): {hint}"));
        }
        return Err(format!("XSTS authorization failed ({status}): {raw}"));
    }

    let xsts: XblResponse = xsts_res
        .json()
        .await
        .map_err(|e| format!("Failed to parse XSTS JSON: {e}"))?;
    let xsts_uhs = xsts
        .display_claims
        .xui
        .first()
        .map(|x| x.uhs.clone())
        .unwrap_or(uhs);

    // 3. Minecraft Services login_with_xbox
    let mc_login_body = serde_json::json!({
        "identityToken": format!("XBL3.x={xsts_uhs};{}", xsts.token)
    });

    let mc_res = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .header("Accept", "application/json")
        .json(&mc_login_body)
        .send()
        .await
        .map_err(|e| format!("Minecraft login_with_xbox failed: {e}"))?;

    if !mc_res.status().is_success() {
        let status = mc_res.status();
        let body = mc_res.text().await.unwrap_or_default();
        return Err(format!("Minecraft Services login error {status}: {body}"));
    }

    let mc_login: McLoginResponse = mc_res
        .json()
        .await
        .map_err(|e| format!("Failed to parse Minecraft login JSON: {e}"))?;

    // 4. Fetch profile (verifies game ownership + gets UUID & username)
    let prof_res = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&mc_login.access_token)
        .send()
        .await
        .map_err(|e| format!("Failed fetching Minecraft profile: {e}"))?;

    if prof_res.status().as_u16() == 404 {
        return Err(
            "This Microsoft account does not own Minecraft: Java Edition.".to_string(),
        );
    }
    if !prof_res.status().is_success() {
        let status = prof_res.status();
        let body = prof_res.text().await.unwrap_or_default();
        return Err(format!("Minecraft profile error {status}: {body}"));
    }

    let profile: McProfileResponse = prof_res
        .json()
        .await
        .map_err(|e| format!("Failed parsing Minecraft profile JSON: {e}"))?;

    let expires_in = mc_login.expires_in.unwrap_or(86400);
    let expires_at_unix = now_unix() + expires_in;
    let clean_uuid = profile.id.replace('-', "");

    Ok(Account {
        id: format!("msa:{clean_uuid}"),
        username: profile.name,
        uuid: clean_uuid,
        kind: AccountKind::Microsoft {
            access_token: mc_login.access_token,
            refresh_token: ms_refresh_token,
            xuid: Some(xsts_uhs),
            expires_at_unix,
        },
    })
}

#[derive(Debug, Serialize)]
struct ElyAuthRequest<'a> {
    username: &'a str,
    password: &'a str,
    #[serde(rename = "clientToken")]
    client_token: &'a str,
    #[serde(rename = "requestUser")]
    request_user: bool,
}

#[derive(Debug, Deserialize)]
struct ElyAuthResponse {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "clientToken")]
    client_token: String,
    #[serde(rename = "selectedProfile")]
    selected_profile: Option<ElyProfile>,
}

#[derive(Debug, Deserialize)]
struct ElyProfile {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct ElyErrorResponse {
    error: Option<String>,
    #[serde(rename = "errorMessage")]
    error_message: Option<String>,
}

pub async fn sign_in_ely_by(
    client: &reqwest::Client,
    login_identity: &str,
    password: &str,
    accent: Color,
) -> Result<Account, String> {
    let client_token = Uuid::new_v4().simple().to_string();
    match try_ely_authenticate(client, login_identity, password, &client_token).await {
        Ok(resp) => Ok(build_ely_account(resp, login_identity)),
        Err(err) if err.to_ascii_lowercase().contains("two factor") => {
            ui::println_warn("Ely.by account is protected with Two-Factor Authentication.");
            let totp = ui::prompt_line(accent, "Enter 6-digit 2FA code", None)?
                .ok_or_else(|| "Cancelled by user.".to_string())?;
            let combined = format!("{password}:{}", totp.trim());
            let resp = try_ely_authenticate(client, login_identity, &combined, &client_token).await?;
            Ok(build_ely_account(resp, login_identity))
        }
        Err(err) => Err(err),
    }
}

async fn try_ely_authenticate(
    client: &reqwest::Client,
    login_identity: &str,
    password: &str,
    client_token: &str,
) -> Result<ElyAuthResponse, String> {
    let req = ElyAuthRequest {
        username: login_identity,
        password,
        client_token,
        request_user: true,
    };

    let res = client
        .post("https://authserver.ely.by/auth/authenticate")
        .json(&req)
        .send()
        .await
        .map_err(|e| format!("Ely.by authentication request failed: {e}"))?;

    if !res.status().is_success() {
        let status = res.status();
        let text = res.text().await.unwrap_or_default();
        if let Ok(err) = serde_json::from_str::<ElyErrorResponse>(&text) {
            let msg = err
                .error_message
                .or(err.error)
                .unwrap_or_else(|| text.clone());
            return Err(msg);
        }
        return Err(format!("Ely.by error {status}: {text}"));
    }

    res.json::<ElyAuthResponse>()
        .await
        .map_err(|e| format!("Invalid Ely.by JSON response: {e}"))
}

fn build_ely_account(resp: ElyAuthResponse, login_identity: &str) -> Account {
    let (uuid, username) = match resp.selected_profile {
        Some(p) => (p.id.replace('-', ""), p.name),
        None => (offline_uuid(login_identity), login_identity.to_string()),
    };
    Account {
        id: format!("ely:{uuid}"),
        username,
        uuid,
        kind: AccountKind::ElyBy {
            access_token: resp.access_token,
            client_token: resp.client_token,
            login_identity: login_identity.to_string(),
        },
    }
}

pub async fn validate_or_refresh_ely_by(
    client: &reqwest::Client,
    account: &mut Account,
) -> Result<(), String> {
    let (access_token, client_token) = match &account.kind {
        AccountKind::ElyBy {
            access_token,
            client_token,
            ..
        } => (access_token.clone(), client_token.clone()),
        _ => return Ok(()),
    };

    let val_res = client
        .post("https://authserver.ely.by/auth/validate")
        .json(&serde_json::json!({
            "accessToken": access_token,
            "clientToken": client_token
        }))
        .send()
        .await;

    if let Ok(r) = val_res
        && r.status().is_success()
    {
        return Ok(());
    }

    let ref_res = client
        .post("https://authserver.ely.by/auth/refresh")
        .json(&serde_json::json!({
            "accessToken": access_token,
            "clientToken": client_token,
            "requestUser": true
        }))
        .send()
        .await
        .map_err(|e| format!("Ely.by token refresh failed: {e}"))?;

    if !ref_res.status().is_success() {
        return Err("Ely.by session expired. Please sign in again via /auth.".to_string());
    }

    let parsed: ElyAuthResponse = ref_res
        .json()
        .await
        .map_err(|e| format!("Invalid Ely.by refresh JSON: {e}"))?;

    if let AccountKind::ElyBy {
        access_token: at,
        client_token: ct,
        ..
    } = &mut account.kind
    {
        *at = parsed.access_token;
        *ct = parsed.client_token;
    }
    if let Some(p) = parsed.selected_profile {
        account.username = p.name;
        account.uuid = p.id.replace('-', "");
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct AuthlibLatestMeta {
    version: String,
    download_url: String,
    checksums: Option<AuthlibChecksums>,
}

#[derive(Debug, Deserialize)]
struct AuthlibChecksums {
    sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub async fn ensure_authlib_injector(
    client: &reqwest::Client,
    dest_path: &Path,
    accent: Color,
) -> Result<PathBuf, String> {
    if dest_path.exists()
        && let Ok(meta) = fs::metadata(dest_path)
        && meta.len() > 10_000
    {
        return Ok(dest_path.to_path_buf());
    }

    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating tools dir: {e}"))?;
    }

    ui::println_dim("Fetching authlib-injector metadata for Ely.by...");

    let (download_url, expected_sha256, version_label) = match client
        .get("https://authlib-injector.yushi.moe/artifact/latest.json")
        .send()
        .await
    {
        Ok(res) if res.status().is_success() => {
            let meta: AuthlibLatestMeta = res
                .json()
                .await
                .map_err(|e| format!("Failed parsing authlib-injector metadata: {e}"))?;
            let sha = meta.checksums.and_then(|c| c.sha256);
            (meta.download_url, sha, meta.version)
        }
        _ => {
            let gh: GhRelease = client
                .get("https://api.github.com/repos/yushijinhun/authlib-injector/releases/latest")
                .header("User-Agent", "mc-cli-launcher")
                .send()
                .await
                .map_err(|e| format!("Failed contacting authlib-injector release API: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Invalid GitHub release JSON for authlib-injector: {e}"))?;
            let asset = gh
                .assets
                .into_iter()
                .find(|a| a.name.ends_with(".jar") && !a.name.contains("sources"))
                .ok_or_else(|| "No jar asset found in authlib-injector GitHub release".to_string())?;
            (asset.browser_download_url, None, gh.tag_name)
        }
    };

    let mut resp = client
        .get(&download_url)
        .header("User-Agent", "mc-cli-launcher")
        .send()
        .await
        .map_err(|e| format!("Failed downloading authlib-injector: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Failed downloading authlib-injector ({}): {}",
            download_url,
            resp.status()
        ));
    }

    let total_size = resp.content_length().unwrap_or(0);
    let tmp_path = dest_path.with_extension("jar.part");
    let mut file =
        fs::File::create(&tmp_path).map_err(|e| format!("Cannot create temp file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download stream error: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Write error: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        let pct = if total_size > 0 {
            ((downloaded * 100) / total_size).min(100) as u8
        } else {
            50
        };
        ui::draw_loading_line(
            accent,
            "authlib-injector",
            pct,
            &format!("v{version_label}"),
        );
    }
    drop(file);

    if let Some(expected) = expected_sha256 {
        let actual: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !actual.eq_ignore_ascii_case(&expected) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "authlib-injector SHA-256 mismatch: expected {expected}, got {actual}"
            ));
        }
    }

    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&tmp_path, dest_path)
        .map_err(|e| format!("Failed saving authlib-injector.jar: {e}"))?;

    ui::draw_loading_line(accent, "authlib-injector", 100, "Ready");
    println!();
    Ok(dest_path.to_path_buf())
}
