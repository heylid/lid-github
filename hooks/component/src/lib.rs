//! The `github` hooks component (`lid:hooks-component@0.1.0`, epic
//! heylid/lid-system-docs#230 IN7/IN8/IN9/IN12; heylid/lid-github#6).
//!
//! Install-time ops only (`register`, `unregister`, `status`, `list_targets`):
//! this component installs a GitHub repository webhook per target repository
//! and subscribes it to `pull_request` + `issues`. Delivery to Lid is direct
//! (signature-verified host-side, no `transform`), so the component declares no
//! `verify`/`transform` ops.
//!
//! Secret discipline: the guest never holds a secret. The slot credential
//! (`github`) is applied host-side by lid-extensions to every `http` hostcall,
//! and the webhook secret is sent as the `{{lid:generated-secret}}` marker,
//! which the host substitutes with the registration's Lid-generated secret
//! just before send. Nothing here trusts its input: repositories and the
//! receiver URL are re-checked, provider answers are size-capped and parsed,
//! and provider error text is truncated before it is echoed.
//!
//! The logic is written against [`Host`]; the wasm exports (wasm32 only) pass
//! the WIT host imports in, and unit tests use a fake. The JSON input/output
//! contract is documented in this crate's `README.md`.

use serde_json::{json, Value};

#[allow(dead_code, clippy::all, unsafe_op_in_unsafe_fn)]
mod bindings {
    wit_bindgen::generate!({ path: "../../wit/hooks", world: "hooks-component" });
}

pub const SLUG: &str = "github";
/// The ops this component declares in its metadata. Metadata-checked at
/// registration (IN8): `mode: component` requires `register`/`unregister`.
pub const OPS: [&str; 4] = ["register", "unregister", "status", "list_targets"];
/// The marker the host substitutes with the registration's generated secret.
pub const GENERATED_SECRET_MARKER: &str = "{{lid:generated-secret}}";
pub const DEFAULT_API_BASE: &str = "https://api.github.com";
/// GitHub webhook events this component subscribes a repository to: exactly the
/// delivered types declared in `hooks/github.yaml`.
pub const WEBHOOK_EVENTS: [&str; 2] = ["pull_request", "issues"];
/// The largest answer the component reads (the host's cap is 1 MiB).
const MAX_RESPONSE: usize = 1024 * 1024;
/// How many `list_targets` pages are followed, at most (100 a page).
const MAX_LIST_PAGES: usize = 10;
const MAX_MESSAGE: usize = 200;

/// What the component needs from the host, as a trait (the component uses the
/// WIT imports; unit tests use a fake). `http` is the hostcall: the host
/// allowlists the URL, substitutes secret markers, applies the bound slot
/// credential, and only then sends -- the guest adds no credential itself.
pub trait Host {
    fn http(&mut self, req: HttpReq) -> Result<HttpResp, String>;
    fn log(&mut self, line: &str);
}

pub struct HttpReq {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub struct HttpResp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResp {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub fn metadata() -> Value {
    json!({ "slug": SLUG, "ops": OPS })
}

/// Runs one op. `input` is JSON text; the ok result is JSON text.
///
/// Provider failures are answers, not guest errors: install-time ops return
/// `{"status": "failed", "error_kind": ..., "message": ..., "provider_status": ...}`
/// with the IN9 error categories (`permission_denied`, `not_found`,
/// `validation_failed`, `rate_limited`, `provider_unavailable`), so the caller
/// (lid-profiles, conducting the install) can record the mapped category
/// instead of the host collapsing a guest error to `guest_refused`. Only an
/// unknown op or unparseable input is a guest error.
pub fn invoke<H: Host>(h: &mut H, op: &str, input: &str) -> Result<String, String> {
    let input: Value = if input.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(input).map_err(|e| format!("input is not JSON: {e}"))?
    };
    match op.replace('-', "_").as_str() {
        "register" => Ok(register(h, &input)),
        "unregister" => Ok(unregister(h, &input)),
        "status" => Ok(status(h, &input)),
        "list_targets" => Ok(list_targets(h, &input)),
        other => Err(format!("unknown op: {other}")),
    }
}

fn register<H: Host>(h: &mut H, input: &Value) -> String {
    let Some(target) = target_of(input) else {
        return failed(
            None,
            None,
            "validation_failed",
            "target: a repository as owner/name is required",
        );
    };
    let Ok((owner, repo)) = parse_repo(&target) else {
        return failed(
            Some(&target),
            None,
            "validation_failed",
            &format!("target {target:?}: must be owner/name"),
        );
    };
    let Some(receiver) = receiver_of(input) else {
        return failed(
            Some(&target),
            None,
            "validation_failed",
            "receiver_url: the Lid receiver URL is required",
        );
    };
    if !valid_receiver_url(&receiver) {
        return failed(
            Some(&target),
            None,
            "validation_failed",
            "receiver_url: must be an https URL",
        );
    }
    let base = api_base_of(input);
    let url = format!("{}/{owner}/{repo}/hooks", repos_url(&base));
    let body = json!({
        "name": "web",
        "active": true,
        "events": WEBHOOK_EVENTS,
        "config": {
            "url": receiver,
            "content_type": "json",
            "secret": GENERATED_SECRET_MARKER,
            "insecure_ssl": "0",
        },
    });
    let req = HttpReq {
        method: "POST".into(),
        url,
        headers: request_headers(true),
        body: body.to_string().into_bytes(),
    };
    match send(h, req) {
        Err((kind, message, status)) => failed(Some(&target), status, kind, &message),
        Ok(resp) if matches!(resp.status, 200 | 201) => match webhook_id_of(resp.body()) {
            Some(id) => json!({
                "status": "installed",
                "target": target,
                "handle": { "id": id, "webhook_id": id },
                "webhook_id": id,
            })
            .to_string(),
            None => failed(
                Some(&target),
                Some(resp.status),
                "provider_unavailable",
                "GitHub answered without a webhook id",
            ),
        },
        Ok(resp) => provider_failed(Some(&target), &resp),
    }
}

fn unregister<H: Host>(h: &mut H, input: &Value) -> String {
    let target = target_of(input);
    let base = api_base_of(input);
    let url = match hook_url(input, &base) {
        Ok(url) => url,
        Err(message) => return failed(target.as_deref(), None, "validation_failed", &message),
    };
    let id = handle_id(input);
    let req = HttpReq {
        method: "DELETE".into(),
        url,
        headers: request_headers(false),
        body: vec![],
    };
    match send(h, req) {
        Err((kind, message, status)) => failed(target.as_deref(), status, kind, &message),
        Ok(resp) if matches!(resp.status, 200 | 202 | 204) => deleted_json(&target, id, false),
        // 404-tolerant (IN9): reconcile treats an already-deleted webhook as done.
        Ok(resp) if resp.status == 404 => deleted_json(&target, id, true),
        Ok(resp) => provider_failed(target.as_deref(), &resp),
    }
}

fn status<H: Host>(h: &mut H, input: &Value) -> String {
    let target = target_of(input);
    let base = api_base_of(input);
    let url = match hook_url(input, &base) {
        Ok(url) => url,
        Err(message) => return failed(target.as_deref(), None, "validation_failed", &message),
    };
    let req = HttpReq {
        method: "GET".into(),
        url,
        headers: request_headers(false),
        body: vec![],
    };
    match send(h, req) {
        Err((kind, message, status)) => failed(target.as_deref(), status, kind, &message),
        Ok(resp) if resp.status == 200 => {
            let id = webhook_id_of(resp.body()).or_else(|| handle_id(input));
            let mut out = json!({ "status": "installed", "exists": true });
            if let Some(target) = &target {
                out["target"] = json!(target);
            }
            if let Some(id) = id {
                out["handle"] = json!({ "id": id, "webhook_id": id });
                out["webhook_id"] = json!(id);
            }
            out.to_string()
        }
        Ok(resp) if resp.status == 404 => {
            let mut out = json!({ "status": "missing", "exists": false });
            if let Some(target) = &target {
                out["target"] = json!(target);
            }
            if let Some(id) = handle_id(input) {
                out["webhook_id"] = json!(id);
            }
            out.to_string()
        }
        Ok(resp) => provider_failed(target.as_deref(), &resp),
    }
}

fn list_targets<H: Host>(h: &mut H, input: &Value) -> String {
    let base = api_base_of(input);
    let mut url = format!(
        "{base}/user/repos?per_page=100&affiliation=owner,collaborator,organization_member"
    );
    let mut targets: Vec<Value> = vec![];
    for _ in 0..MAX_LIST_PAGES {
        let req = HttpReq {
            method: "GET".into(),
            url: url.clone(),
            headers: request_headers(false),
            body: vec![],
        };
        let resp = match send(h, req) {
            Err((kind, message, status)) => return failed(None, status, kind, &message),
            Ok(resp) if resp.status == 200 => resp,
            Ok(resp) => return provider_failed(None, &resp),
        };
        let page: Value = match serde_json::from_slice(resp.body()) {
            Ok(v) => v,
            Err(_) => {
                return failed(
                    None,
                    Some(resp.status),
                    "provider_unavailable",
                    "GitHub answered with unreadable JSON",
                );
            }
        };
        let Some(repos) = page.as_array() else {
            return failed(
                None,
                Some(resp.status),
                "provider_unavailable",
                "GitHub answered with unreadable JSON",
            );
        };
        for repo in repos {
            // Only repositories this token administers are suggested: the
            // `permissions.admin` GitHub reports for the authenticated user.
            // Where GitHub exposes no permission, admin is not determinable
            // and the repository is not suggested (manual entry remains).
            let admin = repo
                .get("permissions")
                .and_then(|p| p.get("admin"))
                .and_then(Value::as_bool);
            if admin != Some(true) {
                continue;
            }
            let Some(full_name) = repo.get("full_name").and_then(Value::as_str) else {
                continue;
            };
            if parse_repo(full_name).is_err() {
                continue;
            }
            let (owner, name) = parse_repo(full_name).expect("checked above");
            let mut entry = json!({
                "target": full_name,
                "full_name": full_name,
                "name": name,
                "owner": owner,
                "admin": true,
                "private": repo.get("private").and_then(Value::as_bool).unwrap_or(false),
            });
            if let Some(id) = repo.get("id").and_then(Value::as_u64) {
                entry["id"] = json!(id);
            }
            targets.push(entry);
        }
        match next_link(resp.header("link")) {
            Some(next) => url = next,
            None => break,
        }
    }
    json!({ "targets": targets }).to_string()
}

// ---- requests, answers, errors ----

fn request_headers(json_body: bool) -> Vec<(String, String)> {
    let mut headers = vec![
        ("accept".into(), "application/vnd.github+json".into()),
        ("x-github-api-version".into(), "2022-11-28".into()),
        ("user-agent".into(), "lid-github-hooks".into()),
    ];
    if json_body {
        headers.push(("content-type".into(), "application/json".into()));
    }
    headers
}

/// Sends one request; a host refusal, a redirect (never followed) or an
/// oversized answer is `provider_unavailable`.
fn send<H: Host>(h: &mut H, req: HttpReq) -> Result<HttpResp, (&'static str, String, Option<u16>)> {
    let what = format!("{} {}", req.method, req.url);
    match h.http(req) {
        Err(reason) => Err((
            "provider_unavailable",
            format!("GitHub request failed ({})", clean(&reason, 100)),
            None,
        )),
        Ok(r) if (300..400).contains(&r.status) => Err((
            "provider_unavailable",
            format!("GitHub answered with a redirect ({})", r.status),
            Some(r.status),
        )),
        Ok(r) if r.body.len() > MAX_RESPONSE => Err((
            "provider_unavailable",
            "GitHub answered with a response that is too large".into(),
            Some(r.status),
        )),
        Ok(r) => {
            h.log(&format!("{what}: status {}", r.status));
            Ok(r)
        }
    }
}

fn provider_failed(target: Option<&str>, resp: &HttpResp) -> String {
    let kind = error_kind(resp.status, resp.body());
    let message = provider_message(resp.body());
    failed(target, Some(resp.status), kind, &message)
}

/// The IN9 mapped categories for a GitHub status. A 403 that says rate limit
/// (abuse detection) is throttling, not a permission refusal.
fn error_kind(status: u16, body: &[u8]) -> &'static str {
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    match status {
        401 | 403 => {
            if text.contains("rate limit") || status == 429 {
                "rate_limited"
            } else {
                "permission_denied"
            }
        }
        404 => "not_found",
        422 => "validation_failed",
        429 => "rate_limited",
        500..=599 => "provider_unavailable",
        _ => "validation_failed",
    }
}

fn provider_message(body: &[u8]) -> String {
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        if let Some(message) = v.get("message").and_then(Value::as_str) {
            if !message.is_empty() {
                return clean(message, MAX_MESSAGE);
            }
        }
    }
    let text = String::from_utf8_lossy(body);
    let text = text.trim();
    if text.is_empty() {
        "GitHub refused the request".into()
    } else {
        clean(text, MAX_MESSAGE)
    }
}

fn failed(target: Option<&str>, status: Option<u16>, kind: &str, message: &str) -> String {
    let mut out = json!({
        "status": "failed",
        "error_kind": kind,
        "message": clean(message, MAX_MESSAGE),
    });
    if let Some(target) = target {
        out["target"] = json!(target);
    }
    if let Some(status) = status {
        out["provider_status"] = json!(status);
    }
    out.to_string()
}

fn deleted_json(target: &Option<String>, id: Option<u64>, already_missing: bool) -> String {
    let mut out = json!({
        "status": "deleted",
        "deleted": true,
        "already_missing": already_missing,
    });
    if let Some(target) = target {
        out["target"] = json!(target);
    }
    if let Some(id) = id {
        out["webhook_id"] = json!(id);
    }
    out.to_string()
}

/// Truncates to `max` chars, flattens whitespace, and never echoes a marker.
fn clean(text: &str, max: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.replace(GENERATED_SECRET_MARKER, "[redacted]");
    flat.chars().take(max).collect()
}

impl HttpResp {
    fn body(&self) -> &[u8] {
        &self.body
    }
}

fn webhook_id_of(body: &[u8]) -> Option<u64> {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("id").and_then(Value::as_u64))
}

/// Parses `Link: <url>; rel="next", <url>; rel="last"` for the next page.
fn next_link(link: Option<&str>) -> Option<String> {
    let link = link?;
    for part in link.split(',') {
        let part = part.trim();
        if !part.contains("rel=\"next\"") && !part.contains("rel=next") {
            continue;
        }
        let start = part.find('<')?;
        let end = part.find('>')?;
        let url = part[start + 1..end].trim();
        if url.starts_with("https://") || url.starts_with("http://") {
            return Some(url.to_string());
        }
    }
    None
}

// ---- input reading (deliberately tolerant of alias spellings) ----

fn str_at<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = v.get(*key).and_then(Value::as_str) {
            let s = s.trim();
            if !s.is_empty() {
                return Some(s);
            }
        }
        // One level of nesting (`registration`, `handle`, `target` objects).
        if let Some(obj) = v.get(*key).and_then(Value::as_object) {
            let _ = obj;
        }
    }
    None
}

fn target_of(input: &Value) -> Option<String> {
    if let Some(s) = str_at(input, &["target", "repository", "repo", "full_name"]) {
        return Some(s.to_string());
    }
    for key in ["registration", "desired"] {
        if let Some(obj) = input.get(key) {
            if let Some(s) = str_at(obj, &["target", "repository", "repo", "full_name"]) {
                return Some(s.to_string());
            }
        }
    }
    if let Some(obj) = input.get("target") {
        if let Some(s) = str_at(obj, &["name", "full_name", "repository", "repo"]) {
            return Some(s.to_string());
        }
    }
    None
}

fn receiver_of(input: &Value) -> Option<String> {
    str_at(
        input,
        &[
            "receiver_url",
            "url",
            "endpoint_url",
            "webhook_url",
            "callback_url",
            "delivery_url",
        ],
    )
    .map(str::to_string)
}

fn api_base_of(input: &Value) -> String {
    str_at(input, &["api_base", "base_url", "api_url"])
        .map(|s| s.trim_end_matches('/').to_string())
        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        .unwrap_or_else(|| DEFAULT_API_BASE.to_string())
}

fn repos_url(base: &str) -> String {
    format!("{base}/repos")
}

/// The existing webhook's id, from the stored handle or the top level. The
/// handle is the JSON this component returned from `register`
/// (`{"id": ..., "webhook_id": ...}`), but a bare number/string and the
/// top-level spellings are accepted too.
fn handle_id(input: &Value) -> Option<u64> {
    let from = |v: &Value| -> Option<u64> {
        match v {
            Value::Number(n) => n.as_u64(),
            Value::String(s) => s.trim().parse().ok(),
            Value::Object(obj) => obj
                .get("id")
                .or_else(|| obj.get("webhook_id"))
                .or_else(|| obj.get("hook_id"))
                .and_then(|v| match v {
                    Value::Number(n) => n.as_u64(),
                    Value::String(s) => s.trim().parse().ok(),
                    _ => None,
                }),
            _ => None,
        }
    };
    if let Some(handle) = input.get("handle") {
        if let Some(id) = from(handle) {
            return Some(id);
        }
    }
    for key in ["webhook_id", "hook_id", "id"] {
        if let Some(v) = input.get(key) {
            if let Some(id) = from(v) {
                return Some(id);
            }
        }
    }
    None
}

/// The URL of the existing webhook: the handle's own GitHub API `url` when the
/// stored handle carries one, else built from target + id.
fn hook_url(input: &Value, base: &str) -> Result<String, String> {
    if let Some(handle) = input.get("handle").and_then(Value::as_object) {
        for key in ["url", "api_url"] {
            if let Some(url) = handle.get(key).and_then(Value::as_str) {
                let url = url.trim();
                if url.starts_with("https://") || url.starts_with("http://") {
                    return Ok(url.to_string());
                }
            }
        }
    }
    let id =
        handle_id(input).ok_or_else(|| "handle: the stored webhook id is required".to_string())?;
    let target = target_of(input)
        .ok_or_else(|| "target: a repository as owner/name is required".to_string())?;
    let (owner, repo) =
        parse_repo(&target).map_err(|_| format!("target {target:?}: must be owner/name"))?;
    Ok(format!("{}/{owner}/{repo}/hooks/{id}", repos_url(base)))
}

fn parse_repo(target: &str) -> Result<(String, String), ()> {
    let (owner, repo) = target.split_once('/').ok_or(())?;
    if repo.contains('/') || !valid_name(owner, 39) || !valid_name(repo, 100) {
        return Err(());
    }
    if owner.starts_with('-') || owner.ends_with('-') || repo == "." || repo == ".." {
        return Err(());
    }
    Ok((owner.to_string(), repo.to_string()))
}

fn valid_name(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn valid_receiver_url(url: &str) -> bool {
    url.len() <= 2048
        && url.starts_with("https://")
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

// ---- the component's exports ----

#[cfg(target_arch = "wasm32")]
mod component {
    use super::bindings::lid::hooks_component::host;
    use super::*;

    struct Wasm;

    impl Host for Wasm {
        fn http(&mut self, req: HttpReq) -> Result<HttpResp, String> {
            host::http_request(&req.method, &req.url, &req.headers, &req.body).map(|r| HttpResp {
                status: r.0,
                headers: r.1,
                body: r.2,
            })
        }
        fn log(&mut self, line: &str) {
            host::log(line);
        }
    }

    struct Component;

    impl bindings::Guest for Component {
        fn invoke(op: String, input: String) -> Result<String, String> {
            super::invoke(&mut Wasm, &op, &input)
        }
        fn metadata() -> String {
            super::metadata().to_string()
        }
    }

    bindings::export!(Component with_types_in bindings);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A fake provider: queued answers, every request recorded. No network,
    /// no secrets -- the guest's requests are asserted, markers and all.
    struct Fake {
        requests: Vec<HttpReq>,
        answers: VecDeque<Result<HttpResp, String>>,
    }

    impl Fake {
        fn new(answers: Vec<Result<HttpResp, String>>) -> Self {
            Fake {
                requests: vec![],
                answers: answers.into(),
            }
        }
        fn one(status: u16, body: &str) -> Self {
            Fake::new(vec![Ok(resp(status, body))])
        }
    }

    impl Host for Fake {
        fn http(&mut self, req: HttpReq) -> Result<HttpResp, String> {
            self.requests.push(req);
            self.answers
                .pop_front()
                .expect("a queued answer per request")
        }
        fn log(&mut self, _line: &str) {}
    }

    fn resp(status: u16, body: &str) -> HttpResp {
        HttpResp {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.as_bytes().to_vec(),
        }
    }

    fn resp_link(status: u16, body: &str, link: &str) -> HttpResp {
        let mut r = resp(status, body);
        r.headers.push(("link".into(), link.into()));
        r
    }

    fn body_json(req: &HttpReq) -> Value {
        serde_json::from_slice(&req.body).expect("request body is JSON")
    }

    const RECEIVER: &str = "https://lid.example.test/v1/source-deliveries/inst/reg";

    #[test]
    fn metadata_names_the_slug_and_ops() {
        let m = metadata();
        assert_eq!(m["slug"], "github");
        assert_eq!(
            m["ops"],
            json!(["register", "unregister", "status", "list_targets"])
        );
    }

    #[test]
    fn register_creates_a_webhook_with_the_marker_secret() {
        let mut fake = Fake::new(vec![Ok(resp(
            201,
            r#"{"id": 987, "url": "https://api.github.com/repos/octo/hello/hooks/987"}"#,
        ))]);
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "register",
                &json!({ "target": "octo/hello", "receiver_url": RECEIVER }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["status"], "installed");
        assert_eq!(out["target"], "octo/hello");
        assert_eq!(out["webhook_id"], 987);
        assert_eq!(out["handle"]["id"], 987);
        let req = &fake.requests[0];
        assert_eq!(req.method, "POST");
        assert_eq!(req.url, "https://api.github.com/repos/octo/hello/hooks");
        let body = body_json(req);
        assert_eq!(body["name"], "web");
        assert_eq!(body["active"], true);
        assert_eq!(body["events"], json!(["pull_request", "issues"]));
        assert_eq!(body["config"]["url"], RECEIVER);
        assert_eq!(body["config"]["content_type"], "json");
        // The guest sends the marker; the host substitutes the real secret.
        assert_eq!(body["config"]["secret"], GENERATED_SECRET_MARKER);
        // The guest never adds a credential: the host applies the slot.
        assert!(!req
            .headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
        assert!(req
            .headers
            .iter()
            .any(|(k, v)| k == "x-github-api-version" && v == "2022-11-28"));
    }

    #[test]
    fn register_accepts_alias_spellings() {
        let mut fake = Fake::one(201, r#"{"id": 1}"#);
        let out = invoke(
            &mut fake,
            "register",
            &json!({ "repository": "octo/hello", "url": RECEIVER }).to_string(),
        )
        .unwrap();
        assert!(out.contains("\"installed\""), "{out}");
    }

    #[test]
    fn register_maps_provider_refusals() {
        let cases = [
            (401, "Bad credentials", "permission_denied"),
            (
                403,
                "Resource not accessible by integration",
                "permission_denied",
            ),
            (404, "Not Found", "not_found"),
            (
                422,
                "Validation Failed: already exists",
                "validation_failed",
            ),
            (429, "too many requests", "rate_limited"),
            (500, "boom", "provider_unavailable"),
            (502, "bad gateway", "provider_unavailable"),
        ];
        for (status, message, kind) in cases {
            let mut fake = Fake::one(
                status,
                &json!({ "message": message, "documentation_url": "https://docs.github.com" })
                    .to_string(),
            );
            let out: Value = serde_json::from_str(
                &invoke(
                    &mut fake,
                    "register",
                    &json!({ "target": "octo/hello", "receiver_url": RECEIVER }).to_string(),
                )
                .unwrap(),
            )
            .unwrap();
            assert_eq!(out["status"], "failed", "{status}");
            assert_eq!(out["error_kind"], kind, "{status}: {out}");
            assert_eq!(out["provider_status"], status);
            assert_eq!(out["message"], message);
        }
    }

    #[test]
    fn register_403_rate_limit_is_throttling_not_permission() {
        let mut fake = Fake::one(
            403,
            r#"{"message": "You have triggered an abuse detection mechanism (rate limit)"}"#,
        );
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "register",
                &json!({ "target": "octo/hello", "receiver_url": RECEIVER }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["error_kind"], "rate_limited");
    }

    #[test]
    fn register_rejects_bad_targets_and_receivers_without_calling_github() {
        for input in [
            json!({ "receiver_url": RECEIVER }),
            json!({ "target": "noslash", "receiver_url": RECEIVER }),
            json!({ "target": "a/b/c", "receiver_url": RECEIVER }),
            json!({ "target": "octo/hello" }),
            json!({ "target": "octo/hello", "receiver_url": "http://lid.example.test/x" }),
            json!({ "target": "octo/hello", "receiver_url": "https://x.test/a b" }),
        ] {
            let mut fake = Fake::new(vec![]);
            let out: Value =
                serde_json::from_str(&invoke(&mut fake, "register", &input.to_string()).unwrap())
                    .unwrap();
            assert_eq!(out["status"], "failed", "{input}");
            assert_eq!(out["error_kind"], "validation_failed", "{input}: {out}");
            assert!(fake.requests.is_empty(), "{input} called GitHub");
        }
    }

    #[test]
    fn unregister_deletes_by_stored_handle() {
        let mut fake = Fake::one(204, "");
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "unregister",
                &json!({ "target": "octo/hello", "handle": { "id": 987 } }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["status"], "deleted");
        assert_eq!(out["already_missing"], false);
        assert_eq!(out["webhook_id"], 987);
        let req = &fake.requests[0];
        assert_eq!(req.method, "DELETE");
        assert_eq!(req.url, "https://api.github.com/repos/octo/hello/hooks/987");
    }

    #[test]
    fn unregister_is_404_tolerant() {
        let mut fake = Fake::one(404, r#"{"message": "Not Found"}"#);
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "unregister",
                &json!({ "target": "octo/hello", "webhook_id": 987 }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["status"], "deleted", "{out}");
        assert_eq!(out["already_missing"], true);
    }

    #[test]
    fn unregister_accepts_a_handle_with_the_api_url() {
        let mut fake = Fake::one(204, "");
        let input = json!({
            "target": "octo/hello",
            "handle": { "id": 5, "url": "https://api.github.com/repos/octo/hello/hooks/5" },
        });
        let out = invoke(&mut fake, "unregister", &input.to_string()).unwrap();
        assert!(out.contains("\"deleted\""), "{out}");
        assert_eq!(
            fake.requests[0].url,
            "https://api.github.com/repos/octo/hello/hooks/5"
        );
    }

    #[test]
    fn unregister_without_a_handle_is_a_validation_failure() {
        let mut fake = Fake::new(vec![]);
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "unregister",
                &json!({ "target": "octo/hello" }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["error_kind"], "validation_failed");
        assert!(fake.requests.is_empty());
    }

    #[test]
    fn status_installed_and_missing() {
        let mut fake = Fake::one(200, r#"{"id": 987}"#);
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "status",
                &json!({ "target": "octo/hello", "handle": { "id": 987 } }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["status"], "installed");
        assert_eq!(out["exists"], true);
        assert_eq!(fake.requests[0].method, "GET");

        let mut fake = Fake::one(404, r#"{"message": "Not Found"}"#);
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "status",
                &json!({ "target": "octo/hello", "handle": { "id": 987 } }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["status"], "missing", "{out}");
        assert_eq!(out["exists"], false);
    }

    #[test]
    fn list_targets_suggests_only_administered_repositories() {
        let page = json!([
            { "id": 1, "name": "hello", "full_name": "octo/hello", "private": true, "permissions": { "admin": true, "push": true } },
            { "id": 2, "name": "other", "full_name": "octo/other", "private": false, "permissions": { "admin": false, "pull": true } },
            { "id": 3, "name": "noperm", "full_name": "octo/noperm", "private": false },
        ])
        .to_string();
        let mut fake = Fake::one(200, &page);
        let out: Value =
            serde_json::from_str(&invoke(&mut fake, "list_targets", "{}").unwrap()).unwrap();
        let targets = out["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 1, "{out}");
        assert_eq!(targets[0]["target"], "octo/hello");
        assert_eq!(targets[0]["full_name"], "octo/hello");
        assert_eq!(targets[0]["owner"], "octo");
        assert_eq!(targets[0]["admin"], true);
        assert_eq!(targets[0]["private"], true);
        assert!(fake.requests[0].url.contains("/user/repos?per_page=100"));
        assert!(fake.requests[0].url.contains("affiliation=owner"));
    }

    #[test]
    fn list_targets_follows_pagination() {
        let link = "<https://api.github.com/user/repos?page=2>; rel=\"next\", \
                    <https://api.github.com/user/repos?page=2>; rel=\"last\"";
        let mut fake = Fake::new(vec![
            Ok(resp_link(
                200,
                r#"[{"id":1,"full_name":"octo/a","permissions":{"admin":true}}]"#,
                link,
            )),
            Ok(resp(
                200,
                r#"[{"id":2,"full_name":"octo/b","permissions":{"admin":true}}]"#,
            )),
        ]);
        let out: Value =
            serde_json::from_str(&invoke(&mut fake, "list_targets", "{}").unwrap()).unwrap();
        let targets = out["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 2, "{out}");
        assert_eq!(fake.requests.len(), 2);
        assert!(
            fake.requests[1].url.contains("page=2"),
            "{}",
            fake.requests[1].url
        );
    }

    #[test]
    fn list_targets_maps_permission_failure_wholly() {
        let mut fake = Fake::one(403, r#"{"message": "Forbidden"}"#);
        let out: Value =
            serde_json::from_str(&invoke(&mut fake, "list_targets", "{}").unwrap()).unwrap();
        assert_eq!(out["status"], "failed");
        assert_eq!(out["error_kind"], "permission_denied");
    }

    #[test]
    fn a_host_refusal_is_provider_unavailable_not_a_guest_error() {
        let mut fake = Fake::new(vec![Err("host not allowed".into())]);
        let out: Value = serde_json::from_str(
            &invoke(
                &mut fake,
                "status",
                &json!({ "target": "octo/hello", "handle": { "id": 1 } }).to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["error_kind"], "provider_unavailable");
    }

    #[test]
    fn unknown_op_and_bad_json_are_guest_errors() {
        let mut fake = Fake::new(vec![]);
        assert!(invoke(&mut fake, "transform", "{}").is_err());
        assert!(invoke(&mut fake, "verify", "{}").is_err());
        assert!(invoke(&mut fake, "register", "not json").is_err());
    }

    #[test]
    fn provider_text_never_echoes_the_marker() {
        let mut fake = Fake::one(
            422,
            &json!({ "message": format!("bad {GENERATED_SECRET_MARKER} secret") }).to_string(),
        );
        let out = invoke(
            &mut fake,
            "register",
            &json!({ "target": "octo/hello", "receiver_url": RECEIVER }).to_string(),
        )
        .unwrap();
        assert!(!out.contains(GENERATED_SECRET_MARKER), "{out}");
    }
}
