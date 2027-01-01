# The `github` hooks component

A wasm component (`lid:hooks-component@0.1.0`, vendored in `../../wit/hooks/`) that Lid runs
through lid-extensions to install this extension's webhooks. Declared in
`../../hooks/github.yaml` in the built-in form:

```yaml
component:
  name: github          # the component's metadata slug
  path: hooks/component # this crate
```

lid-extensions seeds/pins the built bytes by slug at ingest (the pin manifest is
lid-extensions', like `credential-types.toml`); no wasm is committed here. Build it with
`scripts/build-component.sh` (see Development in the top-level README).

## Ops

Metadata: `{"slug": "github", "ops": ["register", "unregister", "status", "list_targets"]}`.
Delivery is `direct` (IN7), so there are no `verify`/`verify_challenge`/`transform` ops:
lid-hooks verifies `X-Hub-Signature-256` host-side and fires `github.pull_request` /
`github.issues` itself.

Every op is install-time, so every op may use the `http-request` hostcall. The host applies
the bound `github` credential slot (from the slot's rules: `api.github.com` is allowlisted)
and substitutes secret markers; the guest never holds or adds a credential. Requests carry
`Accept: application/vnd.github+json` and `X-GitHub-API-Version: 2022-11-28`.

## JSON contract (guest input is JSON text, output is JSON text)

This contract is what this component implements; lid-profiles (which conducts installation,
IN10) is being built against IN8/IN9 in parallel, so alias spellings are accepted where
they are cheap. The canonical field names are the first ones listed.

### register

Input:

```json
{"target": "octo/hello", "receiver_url": "https://<lid receiver URL>"}
```

Aliases accepted: `repository`/`repo`/`full_name` for `target`;
`url`/`endpoint_url`/`webhook_url`/`callback_url`/`delivery_url` for `receiver_url`;
`api_base`/`base_url` overrides the GitHub API base (default `https://api.github.com`;
used by previews with a fake provider).

Effect: `POST /repos/{owner}/{repo}/hooks` with
`{"name":"web","active":true,"events":["pull_request","issues"],"config":{"url":<receiver>,"content_type":"json","secret":"{{lid:generated-secret}}","insecure_ssl":"0"}}`.
The secret value is the marker literal: the host replaces it with the registration's
Lid-generated secret just before send, so GitHub signs with that secret and lid-hooks
verifies with it.

Success (201):

```json
{"status":"installed","target":"octo/hello","handle":{"id":987,"webhook_id":987},"webhook_id":987}
```

`handle` is the structured handle lid-hooks stores (IN9: the GitHub webhook id).

### unregister

Input: `{"target":"octo/hello","handle":{"id":987}}` — the handle this component returned
from `register`. A bare handle number/string, `{"webhook_id":987}`/`{"hook_id":987}`/
`{"id":987}` at the top level, and a handle carrying GitHub's own webhook `url` are also
accepted.

Effect: `DELETE /repos/{owner}/{repo}/hooks/{id}` (or the handle's `url`).
404 is success (IN9 reconcile is 404-tolerant): `already_missing` distinguishes it.

```json
{"status":"deleted","target":"octo/hello","webhook_id":987,"already_missing":false}
```

### status

Input: as `unregister`. Effect: `GET` the webhook.

```json
{"status":"installed","exists":true,"target":"octo/hello","handle":{"id":987,"webhook_id":987},"webhook_id":987}
{"status":"missing","exists":false,"target":"octo/hello","webhook_id":987}
```

A 404 is `missing`, not a failure.

### list_targets

Input: `{}` (optionally `api_base`). Effect: paginated
`GET /user/repos?per_page=100&affiliation=owner,collaborator,organization_member`,
following `Link: rel="next"` for at most 10 pages.

Only repositories GitHub reports the token can administer
(`permissions.admin == true`) are suggested; where permissions are absent, admin is not
determinable and the repository is omitted (manual entry in the `repositories` parameter
remains the fallback, and omission never deletes a registration — IN9).

```json
{"targets":[{"target":"octo/hello","full_name":"octo/hello","name":"hello","owner":"octo","id":1,"admin":true,"private":true}]}
```

### Failures

Provider failures are returned as ok JSON, not as guest errors, so the mapped category
survives the host (a guest `Err` collapses to `guest_refused` in lid-extensions):

```json
{"status":"failed","error_kind":"permission_denied","message":"...","provider_status":403}
```

`error_kind` uses the IN9 categories: 401/403 → `permission_denied` (a 403 whose body says
rate limit → `rate_limited`), 404 → `not_found`, 422 → `validation_failed`, 429 →
`rate_limited`, 5xx / host refusal / redirect / unreadable or oversized answer →
`provider_unavailable`. `target` is included when the op had one. `message` is GitHub's
`message` field (or a trimmed body), whitespace-flattened and truncated; it never contains
the secret marker. Bad targets/receiver URLs and a missing handle are
`validation_failed` without calling GitHub.

Only an unknown op or non-JSON input is a guest error.

## Assumptions about the hostcall/WIT surface (vs lid-extensions)

Checked against heylid/lid-extensions `main` (`3622c5a3`):

- World `lid:hooks-component/host@0.1.0`: `http-request(method, url, headers, body) ->
  result<(status, headers, body), string>`, plus `hmac-verify`/`secret-equal` (verify ops
  only — unused here) and `log`. This component imports the whole host interface; it calls
  only `http-request` and `log`.
- Install-time ops (`register`/`unregister`/`status`/`list_targets`) may use
  `http-request`; `verify`/`transform` may not. `list_targets` spelling on the wire is
  `list_targets`; the guest also accepts `list-targets`.
- Markers `{{lid:generated-secret}}` and `{{lid:verify-token}}` in a request's URL,
  headers or body are substituted host-side with the registration marker secret before
  send. This component sends only `{{lid:generated-secret}}`, as the webhook `config.secret`.
- The slot credential is applied host-side (the credential type's `apply` when loaded,
  else `Authorization: Bearer`), so the guest sends no `Authorization`. `api.github.com`
  is already in the `github` slot's hosts, which is also the hostcall allowlist source.
- Guest output over 1 MiB or containing a secret is refused by the host; this component's
  outputs are small and secret-free by construction.
- Metadata must be `{"slug": ...matching the registration..., "ops": [...]}` with known
  ops; `mode: component` in the hooks file requires `register`/`unregister` (IN8).

## Tests

Unit tests below (`cargo test -p lid-github-hooks`) run against a fake `Host` that records
requests and plays queued GitHub answers: register's request shape and marker, every mapped
error category, 404-tolerant unregister, installed/missing status, admin-filtered and
paginated `list_targets`, and validation without calling GitHub. No network, no secrets.
