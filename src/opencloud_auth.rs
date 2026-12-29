//! Native Roblox OAuth: profile and opt-in read-only experience metadata. No Studio session.
//! The short-lived bearer is private to the typed grant, never serialized or exposed to scripts.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::Deserialize;
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::io::{BufRead, BufReader};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use url::Url;

pub const AUTHORIZE: &str = "https://apis.roblox.com/oauth/v1/authorize";
const TOKEN: &str = "https://apis.roblox.com/oauth/v1/token";
const USERINFO: &str = "https://apis.roblox.com/oauth/v1/userinfo";
pub const REDIRECT: &str = "http://localhost:43821/rustudio/callback";
const CALLBACK: &str = "/rustudio/callback";
// The production redirect is intentionally fixed. Only the native tests
// that actually bind this callback share its process-local reservation.
#[cfg(test)]
static CALLBACK_PORT_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub const SCOPE: &str = "openid profile";
#[path = "opencloud_snapshot.rs"]
mod snapshot;
pub use snapshot::SnapshotTask;
const SNAPSHOT_SCOPE: &str = "openid profile universe:read legacy-asset:manage";
fn scopes(projects: bool, snapshot: bool) -> &'static str {
    if snapshot {
        SNAPSHOT_SCOPE
    } else if projects {
        PROJECT_SCOPE
    } else {
        SCOPE
    }
}
pub const PROJECT_SCOPE: &str = "openid profile universe:read";
const PROJECT_IDENTITY_ONLY_SCOPE: &str = "openid universe:read";
const SNAPSHOT_IDENTITY_ONLY_SCOPE: &str = "openid universe:read legacy-asset:manage";
const CLOUD_REAUTHORIZE: E = "Experience access expired or was rejected; reauthorize on Roblox";
fn contains_scope(scopes: &str, scope: &str) -> bool {
    scopes.split_ascii_whitespace().any(|s| s == scope)
}
const UNIVERSES: &str = "https://apis.roblox.com/cloud/v2/universes";

type E = &'static str;
pub struct Pending {
    listener: TcpListener,
    state: String,
    verifier: String,
    id: String,
    scope: &'static str,
    expected_sub: Option<String>,
}
#[derive(Deserialize, Clone)]
pub struct Identity {
    pub sub: String,
    pub preferred_username: Option<String>,
    pub name: Option<String>,
    #[serde(skip)]
    grant: Option<std::sync::Arc<ProjectGrant>>,
}
impl Identity {
    pub fn project_grant(&self) -> Option<std::sync::Arc<ProjectGrant>> {
        self.grant.clone()
    }
    /// A renewal is explicit and bound to the exact previously granted app,
    /// account and permission set. A profile-only identity cannot elevate it.
    pub fn begin_reauthorize(&self) -> Result<(Pending, String), E> {
        let grant = self
            .grant
            .as_ref()
            .ok_or("No prior experience permission to renew")?;
        if grant.active() {
            return Err("Experience access is still active");
        }
        begin_scope(
            &grant.client_id,
            grant.renewal_scope,
            Some(self.sub.clone()),
        )
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GrantState {
    Active,
    Expired,
    Rejected,
}
pub struct ProjectGrant {
    token: String,
    expires: Instant,
    snapshot: bool,
    client_id: String,
    renewal_scope: &'static str,
    invalidated: AtomicBool,
}
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub path: String,
    pub display_name: Option<String>,
    pub update_time: Option<String>,
    pub group: Option<String>,
    pub user: Option<String>,
    pub visibility: Option<String>,
}
pub fn resource_id(s: &str) -> bool {
    s.len() <= 20
        && !s.starts_with('0')
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u64>().is_ok_and(|n| n > 0)
}
impl ProjectGrant {
    fn new(
        token: String,
        expires: Instant,
        snapshot: bool,
        client_id: &str,
        profile: bool,
    ) -> Self {
        let renewal_scope = match (profile, snapshot) {
            (true, false) => PROJECT_SCOPE,
            (true, true) => SNAPSHOT_SCOPE,
            (false, false) => PROJECT_IDENTITY_ONLY_SCOPE,
            (false, true) => SNAPSHOT_IDENTITY_ONLY_SCOPE,
        };
        Self {
            token,
            expires,
            snapshot,
            client_id: client_id.to_owned(),
            renewal_scope,
            invalidated: AtomicBool::new(false),
        }
    }
    pub fn state(&self) -> GrantState {
        if self.invalidated.load(Ordering::Acquire) {
            GrantState::Rejected
        } else if Instant::now() >= self.expires {
            GrantState::Expired
        } else {
            GrantState::Active
        }
    }
    pub fn active(&self) -> bool {
        self.state() == GrantState::Active
    }
    pub fn remaining(&self) -> Option<Duration> {
        self.active()
            .then(|| self.expires.saturating_duration_since(Instant::now()))
    }
    pub fn renewal_scope(&self) -> &'static str {
        self.renewal_scope
    }
    pub fn snapshot_permission(&self) -> bool {
        self.snapshot
    }
    pub fn invalidate(&self) {
        self.invalidated.store(true, Ordering::Release);
    }
    fn require_active(&self) -> Result<(), E> {
        if self.active() {
            Ok(())
        } else {
            Err(CLOUD_REAUTHORIZE)
        }
    }
    fn rejected(&self) -> E {
        self.invalidate();
        CLOUD_REAUTHORIZE
    }
    pub fn universe(&self, id: &str) -> Result<Project, E> {
        self.universe_via(&direct_agent(), UNIVERSES, id)
    }
    pub fn latest_config(&self, id: &str) -> Result<String, E> {
        self.config_via(
            &direct_agent(),
            "https://apis.roblox.com/creator-configs-public-api/v1/configs/universes",
            id,
        )
    }
    fn config_via(&self, agent: &ureq::Agent, base: &str, id: &str) -> Result<String, E> {
        self.require_active()?;
        if !resource_id(id) {
            return Err("Enter a numeric universe ID");
        }
        let uri=format!("{base}/{id}/repositories/InExperienceConfig/revisions?MaxPageSize=1&SortOrder=SORT_ORDER_DESCENDING");
        let mut r = agent
            .get(uri)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/json")
            .call()
            .map_err(|_| "Cannot reach Roblox config history")?;
        match r.status().as_u16() {
            200 => {}
            401 => return Err(self.rejected()),
            403 => return Err("Roblox did not grant config history access for this experience"),
            404 => return Err("Config history unavailable for this experience"),
            429 => return Err("Roblox rate limit; try again later"),
            _ => return Err("Roblox refused the config history request"),
        }
        #[derive(Deserialize)]
        struct Recent {
            #[serde(default)]
            revisions: Vec<Rev>,
        }
        #[derive(Deserialize)]
        struct Rev {
            version: Option<u64>,
            time: Option<String>,
        }
        let v: Recent = serde_json::from_slice(
            &r.body_mut()
                .with_config()
                .limit(524288)
                .read_to_vec()
                .map_err(|_| "Invalid config history")?,
        )
        .map_err(|_| "Invalid config history")?;
        match v.revisions.as_slice() {
            [] => Ok("No published in-experience config revisions".into()),
            [rev] => {
                let ver = rev.version.ok_or("Missing config revision number")?;
                let when = rev.time.as_deref().unwrap_or("");
                if when.len() > 40
                    || !when
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-:.+ ".contains(&c))
                {
                    return Err("Invalid config revision time");
                }
                Ok(format!("Latest config revision: {ver}  {when}"))
            }
            _ => Err("Unexpected config history page size"),
        }
    }
    fn universe_via(&self, agent: &ureq::Agent, base: &str, id: &str) -> Result<Project, E> {
        self.require_active()?;
        if !resource_id(id) {
            return Err("Enter a numeric universe ID");
        }
        let mut r = agent
            .get(format!("{base}/{id}"))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/json")
            .call()
            .map_err(|_| "Cannot reach Roblox Open Cloud")?;
        match r.status().as_u16() {
            200 => {}
            401 => return Err(self.rejected()),
            403 => return Err("Roblox did not grant access to this experience"),
            404 => return Err("Experience not found or not available to this grant"),
            429 => return Err("Roblox rate limit; try again later"),
            _ => return Err("Roblox refused the experience request"),
        }
        let v: Project = serde_json::from_slice(
            &r.body_mut()
                .with_config()
                .limit(131072)
                .read_to_vec()
                .map_err(|_| "Invalid experience response")?,
        )
        .map_err(|_| "Invalid experience response")?;
        if v.path != format!("universes/{id}")
            || [
                v.display_name.as_ref(),
                v.update_time.as_ref(),
                v.group.as_ref(),
                v.user.as_ref(),
                v.visibility.as_ref(),
            ]
            .into_iter()
            .flatten()
            .any(|s| s.len() > 512 || s.chars().any(char::is_control))
        {
            return Err("Unexpected experience metadata");
        }
        Ok(v)
    }
}
#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    token_type: String,
    scope: Option<String>,
    expires_in: Option<u64>,
}
fn random() -> Result<String, E> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| "OS randomness unavailable")?;
    Ok(URL_SAFE_NO_PAD.encode(b))
}
fn challenge(v: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(v.as_bytes()))
}
pub fn valid_id(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}
pub fn begin(id: &str, projects: bool, snapshot: bool) -> Result<(Pending, String), E> {
    if snapshot && !projects {
        return Err("Select experience access before enabling snapshots");
    }
    begin_scope(id, scopes(projects, snapshot), None)
}
fn begin_scope(
    id: &str,
    scope: &'static str,
    expected_sub: Option<String>,
) -> Result<(Pending, String), E> {
    if log::max_level() >= log::LevelFilter::Debug {
        return Err("Turn off debug/trace logging before using account access");
    }
    if !valid_id(id) {
        return Err("Enter the numeric public client ID from Creator Hub");
    }
    let listener = TcpListener::bind(("127.0.0.1", 43821))
        .map_err(|_| "Local callback port 43821 is unavailable")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Cannot start local callback")?;
    let state = random()?;
    let verifier = random()?;
    let mut u = Url::parse(AUTHORIZE).map_err(|_| "Invalid authorization endpoint")?;
    u.query_pairs_mut().extend_pairs([
        ("client_id", id),
        ("response_type", "code"),
        ("scope", scope),
        ("redirect_uri", REDIRECT),
        ("state", &state),
        ("code_challenge", &challenge(&verifier)),
        ("code_challenge_method", "S256"),
    ]);
    Ok((
        Pending {
            listener,
            state,
            verifier,
            id: id.to_owned(),
            scope,
            expected_sub,
        },
        u.into(),
    ))
}
enum Callback {
    Code(String),
    Denied,
    Ignore,
}
fn parse_request(line: &str, host: &str, expected: &str) -> Callback {
    let words: Vec<_> = line.split_ascii_whitespace().collect();
    if words.len() != 3
        || words[0] != "GET"
        || words[2] != "HTTP/1.1"
        || !host.eq_ignore_ascii_case("localhost:43821")
    {
        return Callback::Ignore;
    }
    let Some((path, q)) = words[1].split_once('?') else {
        return Callback::Ignore;
    };
    if path != CALLBACK || q.len() > 6144 {
        return Callback::Ignore;
    }
    let mut state = None;
    let mut code = None;
    let mut error = false;
    for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
        match &*k {
            "state" if state.is_none() => state = Some(v.into_owned()),
            "code" if code.is_none() => code = Some(v.into_owned()),
            "error" if !error => error = true,
            "state" | "code" | "error" => return Callback::Ignore,
            _ => {}
        }
    }
    if state.as_deref() != Some(expected) {
        return Callback::Ignore;
    }
    match (code, error) {
        (Some(v), false)
            if !v.is_empty() && v.len() <= 4096 && !v.chars().any(char::is_control) =>
        {
            Callback::Code(v)
        }
        (None, true) => Callback::Denied,
        _ => Callback::Ignore,
    }
}
fn read_head(s: &mut TcpStream, expected: &str) -> Callback {
    if s.set_nonblocking(true).is_err() {
        return Callback::Ignore;
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut buf = Vec::new();
    let mut block = [0u8; 1024];
    while Instant::now() < deadline && buf.len() <= 8192 {
        match s.read(&mut block) {
            Ok(0) => return Callback::Ignore,
            Ok(n) => {
                buf.extend_from_slice(&block[..n]);
                if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    if end + 4 > 8192 {
                        return Callback::Ignore;
                    }
                    let Ok(head) = std::str::from_utf8(&buf[..end]) else {
                        return Callback::Ignore;
                    };
                    let mut lines = head.split("\r\n");
                    let first = lines.next().unwrap_or("");
                    let mut host = None;
                    for h in lines {
                        let Some((k, v)) = h.split_once(':') else {
                            return Callback::Ignore;
                        };
                        if k.eq_ignore_ascii_case("host") {
                            if host.is_some() {
                                return Callback::Ignore;
                            }
                            host = Some(v.trim());
                        }
                    }
                    return parse_request(first, host.unwrap_or(""), expected);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(8))
            }
            Err(_) => return Callback::Ignore,
        }
    }
    Callback::Ignore
}
fn response(s: &mut TcpStream, accepted: bool) {
    let (status, body) = if accepted {
        ("200 OK", "Return to RuStudio. You may close this tab.")
    } else {
        ("400 Bad Request", "Not a valid RuStudio callback.")
    };
    let _=write!(s,"HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'\r\nConnection: close\r\n\r\n{body}",body.len());
}
pub fn complete(p: Pending, stop: &AtomicBool) -> Result<Identity, E> {
    let deadline = Instant::now() + Duration::from_secs(120);
    let code = loop {
        if stop.load(Ordering::Acquire) {
            return Err("Sign-in cancelled");
        }
        if Instant::now() >= deadline {
            return Err("Sign-in timed out");
        }
        match p.listener.accept() {
            Ok((mut stream, peer)) if peer.ip().is_loopback() => {
                match read_head(&mut stream, &p.state) {
                    Callback::Code(v) => {
                        response(&mut stream, true);
                        break v;
                    }
                    Callback::Denied => {
                        response(&mut stream, true);
                        return Err("Authorization declined");
                    }
                    Callback::Ignore => response(&mut stream, false),
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50))
            }
            Err(_) => return Err("Local callback is unavailable"),
        }
    };
    drop(p.listener);
    if stop.load(Ordering::Acquire) {
        return Err("Sign-in cancelled");
    }
    let user = exchange(&p.id, &p.verifier, &code, p.scope)?;
    if stop.load(Ordering::Acquire) {
        return Err("Sign-in cancelled");
    }
    same_account(p.expected_sub.as_deref(), &user)?;
    Ok(user)
}
fn direct_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}
fn same_account(expected: Option<&str>, user: &Identity) -> Result<(), E> {
    if expected.is_some_and(|sub| sub != user.sub) {
        Err("Reauthorization returned another Roblox account; sign out to switch accounts")
    } else {
        Ok(())
    }
}
fn exchange(id: &str, verifier: &str, code: &str, scope: &'static str) -> Result<Identity, E> {
    exchange_scope_via(&direct_agent(), TOKEN, USERINFO, id, verifier, code, scope)
}
#[cfg(test)]
fn exchange_via(
    a: &ureq::Agent,
    token_url: &str,
    profile_url: &str,
    id: &str,
    verifier: &str,
    code: &str,
    projects: bool,
    snapshot: bool,
) -> Result<Identity, E> {
    exchange_scope_via(
        a,
        token_url,
        profile_url,
        id,
        verifier,
        code,
        scopes(projects, snapshot),
    )
}
fn exchange_scope_via(
    a: &ureq::Agent,
    token_url: &str,
    profile_url: &str,
    id: &str,
    verifier: &str,
    code: &str,
    requested: &'static str,
) -> Result<Identity, E> {
    if log::max_level() >= log::LevelFilter::Debug {
        return Err("Turn off debug/trace logging before using account access");
    }
    let data = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs([
            ("grant_type", "authorization_code"),
            ("client_id", id),
            ("redirect_uri", REDIRECT),
            ("code", code),
            ("code_verifier", verifier),
        ])
        .finish();
    // Bound lifetime from the start of the exchange, never after userinfo.
    let token_requested_at = Instant::now();
    let mut r = a
        .post(token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .send(data.as_bytes())
        .map_err(|_| "Cannot reach Roblox token service")?;
    if r.status().as_u16() != 200 {
        return Err("Roblox refused the code exchange");
    }
    let t: Tokens = serde_json::from_slice(
        &r.body_mut()
            .with_config()
            .limit(65536)
            .read_to_vec()
            .map_err(|_| "Invalid token response")?,
    )
    .map_err(|_| "Invalid token response")?;
    if !t.token_type.eq_ignore_ascii_case("bearer")
        || t.access_token.is_empty()
        || t.access_token.len() > 32768
        || !t.access_token.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err("Invalid access token");
    }
    let explicitly_granted = contains_scope(requested, "legacy-asset:manage")
        && t.scope.as_ref().is_some_and(|s| {
            contains_scope(s, "legacy-asset:manage") && contains_scope(s, "universe:read")
        });
    let returned = t.scope.as_deref().unwrap_or(requested);
    if !returned
        .split_ascii_whitespace()
        .all(|sc| contains_scope(requested, sc))
    {
        return Err("Unexpected permission scope");
    }
    if !contains_scope(returned, "openid") {
        return Err("Roblox did not grant account identity access");
    }
    let project_granted =
        contains_scope(requested, "universe:read") && contains_scope(returned, "universe:read");
    let profile_granted = contains_scope(returned, "profile");
    let mut r = a
        .get(profile_url)
        .header("Authorization", format!("Bearer {}", t.access_token))
        .call()
        .map_err(|_| "Cannot reach Roblox profile service")?;
    if r.status().as_u16() != 200 {
        return Err("Roblox refused the profile request");
    }
    let mut u: Identity = serde_json::from_slice(
        &r.body_mut()
            .with_config()
            .limit(32768)
            .read_to_vec()
            .map_err(|_| "Invalid profile response")?,
    )
    .map_err(|_| "Invalid profile response")?;
    if u.sub.is_empty()
        || u.sub.len() > 255
        || [Some(&u.sub), u.preferred_username.as_ref(), u.name.as_ref()]
            .into_iter()
            .flatten()
            .any(|v| v.chars().any(char::is_control) || v.len() > 255)
    {
        return Err("Invalid profile fields");
    }
    if project_granted {
        let ttl = t.expires_in.unwrap_or(900).min(900).saturating_sub(5);
        // Preserve only the in-memory prior granted scope/app so even a grant
        // that expires during exchange can be explicitly renewed. It cannot be used.
        u.grant = Some(std::sync::Arc::new(ProjectGrant::new(
            t.access_token,
            token_requested_at + Duration::from_secs(ttl),
            explicitly_granted,
            id,
            profile_granted,
        )));
    }
    Ok(u)
}
#[cfg(test)]
pub(super) fn test_identity(snapshot: bool) -> Identity {
    test_identity_with_deadline(snapshot, Instant::now() + Duration::from_secs(30))
}
#[cfg(test)]
pub(super) fn test_identity_with_deadline(snapshot: bool, expires: Instant) -> Identity {
    Identity {
        sub: "fixture".into(),
        preferred_username: None,
        name: None,
        grant: Some(std::sync::Arc::new(ProjectGrant::new(
            "synthetic-only".into(),
            expires,
            snapshot,
            "12345",
            true,
        ))),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_authorize_and_cancelled_callback() {
        let _callback_port = CALLBACK_PORT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let (p, url) =
            begin("12345", false, false).expect("fixed callback port free in isolated test");
        assert_eq!(
            p.listener.local_addr().unwrap().ip().to_string(),
            "127.0.0.1"
        );
        let u = Url::parse(&url).unwrap();
        assert_eq!(u.origin().ascii_serialization(), "https://apis.roblox.com");
        assert_eq!(u.path(), "/oauth/v1/authorize");
        let q: std::collections::BTreeMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["scope"], "openid profile");
        assert_eq!(q["redirect_uri"], REDIRECT);
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["code_challenge"], challenge(&p.verifier));
        assert_eq!(q["state"], p.state);
        assert!(p.state.len() >= 43 && p.verifier.len() >= 43);
        assert_ne!(p.verifier, p.state);
        assert!(!q.contains_key("client_secret") && !q.contains_key("code_verifier"));
        let state = p.state.clone();
        let cb = std::thread::spawn(move || complete(p, &AtomicBool::new(false)));
        let mut s = TcpStream::connect(("127.0.0.1", 43821)).unwrap();
        write!(s,"GET /rustudio/callback?state={state}&error=access_denied HTTP/1.1\r\nHost: localhost:43821\r\n\r\n").unwrap();
        let mut reply = String::new();
        s.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 200"));
        assert_eq!(cb.join().unwrap().err(), Some("Authorization declined"));
    }
    #[test]
    fn s256_rfc7636() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        )
    }
    #[test]
    fn callback_contract() {
        let get = |q: &str| format!("GET /rustudio/callback?{q} HTTP/1.1");
        assert!(
            matches!(parse_request(&get("state=s&code=ok"),"localhost:43821","s"),Callback::Code(c) if c=="ok")
        );
        assert!(matches!(
            parse_request(&get("state=s&error=access_denied"), "localhost:43821", "s"),
            Callback::Denied
        ));
        for q in [
            "state=x&code=c",
            "code=no-state",
            "state=s&code=",
            "state=s&code=a&code=b",
            "state=s&state=x&code=a",
            "state=s&code=a&error=x",
            "state=s&code=%0A",
        ] {
            assert!(
                matches!(
                    parse_request(&get(q), "localhost:43821", "s"),
                    Callback::Ignore
                ),
                "{q}"
            )
        }
        for l in [
            "GET https://example.com/rustudio/callback?state=s&code=x HTTP/1.1",
            "GET //example.com/rustudio/callback?state=s&code=x HTTP/1.1",
            "POST /rustudio/callback?state=s&code=x HTTP/1.1",
        ] {
            assert!(matches!(
                parse_request(l, "localhost:43821", "s"),
                Callback::Ignore
            ))
        }
        assert!(matches!(
            parse_request(&get("state=s&code=ok"), "other:43821", "s"),
            Callback::Ignore
        ))
    }
    #[test]
    fn invalid_client_ids() {
        for x in ["", " a ", "123x", "https://example.com", "42\n"] {
            assert!(!valid_id(x))
        }
        assert!(valid_id("100000001"))
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;
    pub(super) fn server(
        replies: Vec<(u16, String)>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        let h = std::thread::spawn(move || {
            let mut out = vec![];
            for (status, body) in replies {
                let (mut c, _) = l.accept().unwrap();
                c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut r = BufReader::new(&mut c);
                let mut req = String::new();
                let mut size = 0;
                loop {
                    let mut b = String::new();
                    assert!(r.read_line(&mut b).unwrap() > 0);
                    req += &b;
                    if let Some((k, v)) = b.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            size = v.trim().parse().unwrap()
                        }
                    }
                    if b == "\r\n" {
                        break;
                    }
                }
                let mut b = vec![0; size];
                r.read_exact(&mut b).unwrap();
                req += &String::from_utf8_lossy(&b);
                out.push(req);
                write!(c,"HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
            out
        });
        (format!("http://{at}"), h)
    }
    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(4)))
            .build()
            .into()
    }
    #[test]
    fn snapshot_scope_is_separate_and_requires_explicit_grant() {
        assert_eq!(scopes(false, false), "openid profile");
        assert_eq!(scopes(true, false), "openid profile universe:read");
        assert_eq!(
            scopes(true, true),
            "openid profile universe:read legacy-asset:manage"
        );
        for (explicit, available) in [
            (None, false),
            (Some(PROJECT_SCOPE), false),
            (Some(SNAPSHOT_SCOPE), true),
        ] {
            let mut t = serde_json::json!({"access_token":"synthetic-only","token_type":"Bearer","expires_in":900});
            if let Some(s) = explicit {
                t["scope"] = s.into();
            }
            let (origin, wire) = server(vec![
                (200, t.to_string()),
                (200, r#"{"sub":"fixture"}"#.into()),
            ]);
            let user = exchange_via(
                &agent(),
                &format!("{origin}/token"),
                &format!("{origin}/user"),
                "123",
                "v",
                "code",
                true,
                true,
            )
            .unwrap();
            assert_eq!(user.project_grant().unwrap().can_snapshot(), available);
            assert_eq!(wire.join().unwrap().len(), 2);
        }
        let(t,h)=server(vec![(200,serde_json::json!({"access_token":"synthetic-only","token_type":"Bearer","scope":SNAPSHOT_SCOPE}).to_string())]);
        assert!(exchange_via(
            &agent(),
            &format!("{t}/token"),
            &format!("{t}/user"),
            "123",
            "v",
            "code",
            true,
            false
        )
        .is_err());
        assert_eq!(h.join().unwrap().len(), 1);
    }
    #[test]
    fn expiry_renewal_uses_same_app_account_and_only_granted_scopes() {
        let _callback_port = CALLBACK_PORT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        // Request snapshot, but Roblox grants only openid + universe read.
        // The zero-second lifetime is kept as an expired context, not a live grant.
        let (origin, wire) = server(vec![
            (200, serde_json::json!({"access_token":"synthetic-only","token_type":"Bearer","scope":"openid universe:read","expires_in":3,"refresh_token":"ignored-fixture"}).to_string()),
            (200, r#"{"sub":"fixture"}"#.into()),
        ]);
        let user = exchange_via(
            &agent(),
            &format!("{origin}/token"),
            &format!("{origin}/user"),
            "12345",
            "v",
            "code",
            true,
            true,
        )
        .unwrap();
        let grant = user.project_grant().unwrap();
        assert_eq!(grant.state(), GrantState::Expired);
        assert!(!grant.can_snapshot() && grant.remaining().is_none());
        assert_eq!(grant.renewal_scope(), PROJECT_IDENTITY_ONLY_SCOPE);
        assert_eq!(
            grant.universe_via(&agent(), &origin, "12").err(),
            Some(CLOUD_REAUTHORIZE)
        );
        let seen = wire.join().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen
            .iter()
            .all(|r| !r.contains("ignored-fixture") && !r.contains("client_secret")));
        let (pending, url) = user.begin_reauthorize().unwrap();
        let q: std::collections::BTreeMap<_, _> = Url::parse(&url)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
        assert_eq!(q["client_id"], "12345");
        assert_eq!(q["scope"], PROJECT_IDENTITY_ONLY_SCOPE);
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["code_challenge"], challenge(&pending.verifier));
        assert_eq!(pending.expected_sub.as_deref(), Some("fixture"));
        assert!(
            !q.contains_key("client_secret")
                && !q.contains_key("refresh_token")
                && !q.contains_key("code_verifier")
        );
        assert_eq!(
            complete(pending, &AtomicBool::new(true)).err(),
            Some("Sign-in cancelled")
        );
        // The active state and a profile-only identity cannot use renewal to request more scope.
        assert!(test_identity(false).begin_reauthorize().is_err());
        let profile: Identity = serde_json::from_str(r#"{"sub":"fixture"}"#).unwrap();
        assert!(profile.begin_reauthorize().is_err());
    }
    #[test]
    fn explicit_snapshot_renewal_retains_grant_and_rejects_account_switch() {
        let _callback_port = CALLBACK_PORT_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let user = test_identity_with_deadline(true, Instant::now());
        let g = user.project_grant().unwrap();
        let (p, url) = user.begin_reauthorize().unwrap();
        let q: std::collections::BTreeMap<_, _> = Url::parse(&url)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
        assert_eq!(q["scope"], SNAPSHOT_SCOPE);
        assert_eq!(q["client_id"], "12345");
        assert_eq!(p.expected_sub.as_deref(), Some(user.sub.as_str()));
        let mut other = test_identity(true);
        other.sub = "different-fixture".into();
        assert!(same_account(p.expected_sub.as_deref(), &other).is_err());
        assert!(same_account(p.expected_sub.as_deref(), &user).is_ok());
        assert_eq!(
            complete(p, &AtomicBool::new(true)).err(),
            Some("Sign-in cancelled")
        );
        assert_eq!(g.state(), GrantState::Expired);
        assert!(user.project_grant().is_some());
    }
    #[test]
    fn http_401_invalidates_shared_grant_but_403_does_not() {
        for config in [false, true] {
            let (origin, wire) = server(vec![(401, "{}".into())]);
            let user = test_identity(true);
            let grant = user.project_grant().unwrap();
            let cloned = grant.clone();
            let result = if config {
                grant.config_via(&agent(), &origin, "12").map(|_| ())
            } else {
                grant.universe_via(&agent(), &origin, "12").map(|_| ())
            };
            assert_eq!(result.err(), Some(CLOUD_REAUTHORIZE));
            assert_eq!(cloned.state(), GrantState::Rejected);
            assert!(!cloned.can_snapshot());
            assert_eq!(
                cloned.universe_via(&agent(), &origin, "12").err(),
                Some(CLOUD_REAUTHORIZE)
            );
            assert_eq!(
                cloned.config_via(&agent(), &origin, "12").err(),
                Some(CLOUD_REAUTHORIZE)
            );
            assert_eq!(wire.join().unwrap().len(), 1);
        }
        let (origin, wire) = server(vec![(403, "{}".into())]);
        let g = test_identity(false).project_grant().unwrap();
        assert_eq!(
            g.universe_via(&agent(), &origin, "12").err(),
            Some("Roblox did not grant access to this experience")
        );
        assert_eq!(g.state(), GrantState::Active); // Resource denial is not a token expiry.
        assert_eq!(wire.join().unwrap().len(), 1);
    }
    #[test]
    fn exchange_uses_restricted_headers_and_no_secret() {
        let(t,h)=server(vec![(200,r#"{"access_token":"unit-fixture","token_type":"Bearer","scope":"openid profile","refresh_token":"unused-fixture","id_token":"ignored-fixture"}"#.into()),(200,r#"{"sub":"a-scoped-user","preferred_username":"LocalFixture"}"#.into())]);
        let who = exchange_via(
            &agent(),
            &format!("{t}/token"),
            &format!("{t}/userinfo"),
            "12345",
            "unit-verifier",
            "mock-code",
            false,
            false,
        )
        .unwrap();
        assert_eq!(who.sub, "a-scoped-user");
        assert_eq!(who.preferred_username.as_deref(), Some("LocalFixture"));
        let req = h.join().unwrap();
        assert_eq!(req.len(), 2);
        let p = &req[0];
        assert!(p.starts_with("POST /token "));
        for needed in [
            "client_id=12345",
            "code_verifier=unit-verifier",
            "code=mock-code",
            "redirect_uri=",
        ] {
            assert!(p.contains(needed))
        }
        assert!(req[1].starts_with("GET /userinfo "));
        assert!(req[1]
            .to_ascii_lowercase()
            .contains("authorization: bearer unit-fixture"));
        for r in &req {
            assert!(!r.to_ascii_lowercase().contains("cookie:"));
            assert!(!r.contains("client_secret"));
            assert!(!r.contains("unused-fixture"))
        }
    }
    #[test]
    fn opt_in_cloud_project_is_read_only() {
        let(t,h)=server(vec![
            (200,r#"{"access_token":"unit-fixture","token_type":"Bearer","scope":"openid profile universe:read","expires_in":899}"#.into()),
            (200,r#"{"sub":"42","name":"Fixture"}"#.into()),
            (200,r#"{"path":"universes/123","displayName":"Fixture Experience","group":"groups/6","visibility":"PRIVATE"}"#.into())
        ]);
        let who = exchange_via(
            &agent(),
            &format!("{t}/token"),
            &format!("{t}/userinfo"),
            "888",
            "v",
            "c",
            true,
            false,
        )
        .unwrap();
        let g = who.project_grant().unwrap();
        let p = g
            .universe_via(&agent(), &format!("{t}/cloud/v2/universes"), "123")
            .unwrap();
        assert_eq!(p.display_name.as_deref(), Some("Fixture Experience"));
        assert_eq!(p.group.as_deref(), Some("groups/6"));
        let seen = h.join().unwrap();
        assert_eq!(seen.len(), 3);
        assert!(seen[2].starts_with("GET /cloud/v2/universes/123 "));
        assert!(seen[2]
            .to_ascii_lowercase()
            .contains("authorization: bearer unit-fixture"));
        assert!(!seen[2].to_ascii_lowercase().contains("cookie:"));
        for bad in [
            "",
            "0",
            "123/places",
            "https://example.test/",
            "00123",
            "18446744073709551616",
        ] {
            assert!(!resource_id(bad))
        }
    }
    #[test]
    fn in_experience_config_history_is_scoped_and_omits_values() {
        let(t,h)=server(vec![(200,r#"{"revisions":[{"version":7,"time":"2026-12-01T10:00:00Z","changes":{"internal":"must-not-display"}}]}"#.into()),(403,r#"{"error":"private text"}"#.into())]);
        let g = ProjectGrant::new(
            "unit-fixture".into(),
            Instant::now() + Duration::from_secs(10),
            false,
            "12345",
            true,
        );
        let out = g.config_via(&agent(), &t, "123").unwrap();
        assert!(out.contains("7"));
        assert!(!out.contains("internal"));
        assert!(!out.contains("must-not-display"));
        assert_eq!(
            g.config_via(&agent(), &t, "999").err(),
            Some("Roblox did not grant config history access for this experience")
        );
        let seen = h.join().unwrap();
        assert!(seen[0].starts_with("GET /123/repositories/InExperienceConfig/revisions?MaxPageSize=1&SortOrder=SORT_ORDER_DESCENDING "));
        assert!(seen[0]
            .to_ascii_lowercase()
            .contains("authorization: bearer unit-fixture"));
    }
    #[test]
    fn unauthorized_metadata_does_not_open_a_project() {
        for (status, body, msg) in [
            (403, "{}", "Roblox did not grant access to this experience"),
            (
                200,
                r#"{"path":"universes/999"}"#,
                "Unexpected experience metadata",
            ),
        ] {
            let (t, h) = server(vec![(status, body.into())]);
            let g = ProjectGrant::new(
                "unit-fixture".into(),
                Instant::now() + Duration::from_secs(10),
                false,
                "12345",
                true,
            );
            assert_eq!(g.universe_via(&agent(), &t, "123").err(), Some(msg));
            assert_eq!(h.join().unwrap().len(), 1)
        }
    }
    #[test]
    fn refusals_fail_closed() {
        for (status, b, expect) in [
            (302, "", "Roblox refused the code exchange"),
            (
                403,
                r#"{"secret":"never-reflect"}"#,
                "Roblox refused the code exchange",
            ),
            (
                200,
                r#"{"access_token":"f","token_type":"Bearer","scope":"openid universe-places:write"}"#,
                "Unexpected permission scope",
            ),
            (
                200,
                r#"{"access_token":"f","token_type":"other"}"#,
                "Invalid access token",
            ),
        ] {
            let (t, h) = server(vec![(status, b.into())]);
            let e = exchange_via(
                &agent(),
                &format!("{t}/token"),
                &format!("{t}/userinfo"),
                "123",
                "v",
                "c",
                false,
                false,
            )
            .err();
            assert_eq!(e, Some(expect));
            assert_eq!(h.join().unwrap().len(), 1)
        }
    }
}
