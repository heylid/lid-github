# lid-github

The GitHub extension for [Lid](https://heylid.com), and the first extension built on Lid's
extension format. It is built into Lid: Lid pins a commit of this repository and ships it.

## What it does

Add the **GitHub** integration to a profile and every sandbox of that profile can use GitHub
as you:

- `gh` and `git` are signed in (over HTTPS), so the agent clones, pushes a branch and opens
  pull requests with `gh pr create`. Its commits carry the name and email you set.
- Optionally, GitHub's remote MCP server (`https://api.githubcopilot.com/mcp/`) is added to
  the agent's tools. It offers the toolsets `context`, `repos`, `issues`, `pull_requests`,
  `actions` and `git` (about 49 tools), set with the `X-MCP-Toolsets` header, so GitHub does
  not use up the session's tool budget (Lid offers at most 96 MCP tools in all).
- Optionally, Lid receives GitHub events as hooks (epic #230): install a webhook in each
  repository named under **Webhook repositories** and handlers fire on `github.pull_request`
  and `github.issues`. Installing needs webhook-admin permission on the token, distinct
  from the sandbox's `gh` permissions (see Setup guide, Webhooks).
- The agent is told to work on a branch and never push to a repository's default branch.

The token never enters the sandbox. The sandbox holds a stand-in value, and Lid's egress
proxy replaces it with the real token on requests to `github.com`, `api.github.com`,
`uploads.github.com` (`gh release upload`), `gist.github.com` and `api.githubcopilot.com` (in an `Authorization: Bearer` header, or in `Authorization: Basic`,
which is what git sends).

### Settings

| Where | Name | Meaning |
|---|---|---|
| Integration | Git name, Git email | `user.name` and `user.email` for commits (required). |
| Integration | GitHub personal access token | A credential slot, see below. |
| Integration | Webhook repositories (optional) | Repositories (`owner/name`, one per line) Lid installs a GitHub webhook in for `github.pull_request`/`github.issues`. Empty is no webhooks. Needs webhook-admin permission on the token. |
| Attachment | `git` (default on) | Sign `gh` and git in. Writes `~/.config/gh/hosts.yml` and `~/.git-credentials` (mode `0600`) and sets git's credential helper and identity, on every boot. |
| Attachment | `mcp` (default off) | Add GitHub's remote MCP server. |

### The token

Create a personal access token on GitHub and give it to the integration (Lid stores it as a
credential and shows the hosts it will be sent to). It needs:

- a **classic** token with the `repo` scope; or
- a **fine-grained** token with **Contents** and **Pull requests** read and write, plus
  **Metadata** read, on the repositories the agent works in.

Also:

- To push changes to `.github/workflows`, a classic token needs `workflow`, and a
  fine-grained token needs **Workflows** read and write.
- With `mcp` on, the toolsets need more: **Issues** and **Actions** permissions for a
  fine-grained token.
- Only for webhooks: installing a webhook needs **Administration** read and write
  (fine-grained) or repo admin via the classic `repo` scope, on each repository in
  **Webhook repositories**. That is separate from (and not implied by) the Contents/Pull
  requests permissions the sandbox's `gh` uses.
- A fine-grained token covers one owner (a user or an organization), and an organization may
  need to approve it before it works.

The agent can do anything the token can, so give it the narrowest token that works.

## Hooks (webhooks in)

`hooks/github.yaml` (named by `lid-extension.yaml`'s `hooks:`) declares this integration's
event types for epic #230: `github.pull_request` and `github.issues`, delivered direct
(signature-verified by Lid over `X-Hub-Signature-256`, secret generated per registration),
with subset JSON Schemas carrying titles, descriptions and examples. Registration mode is
`component`: the `github` hooks component (`hooks/component/`, slug `github`) installs one
repository webhook per entry in the instance's **Webhook repositories** parameter
(`repositories`, a `component_list` target: the Webhooks section shows **Repositories (N)**
with an Edit modal listing the installed repositories — each removable, with admins-it
repositories searchable to add and manual `owner/name` entry as fallback — and Save presses
Install), via lid-extensions hostcalls with the `github` credential slot applied
host-side. Its ops are `register` (create the webhook, secret sent as a host-substituted
marker), `unregister` (delete by stored webhook id, 404-tolerant), `status` (installed vs
missing) and `list_targets` (repositories the token administers, where GitHub exposes
that). The JSON contract, and the assumptions made about the still-landing lid-profiles
ingest spellings, are in [`hooks/component/README.md`](hooks/component/README.md). Webhook
installation needs Administration/repo-admin permission on the token, distinct from the
sandbox's `gh` permissions; see the setup guide's Webhooks section.

## The setup guide

`setup.md` is the extension's setup guide, named by `setup: setup.md` in `lid-extension.yaml`. Lid
serves it to the person connecting GitHub and to Lid's setup agent, which reads it before telling
the user what to create. It covers where to create the credential, the exact permissions and
why, what to enter for each setting, and a Failures table that maps an error to its fix. It chooses between a fine-grained and a classic token, and covers organizations that
restrict tokens or require SAML single sign-on.
It is Markdown, at most 16 KiB, with no templates (`{{ ... }}`), and it must keep a `## Failures`
section. Every step is checked against the provider's current documentation, which the guide
links; the provider's wording may change, so update the guide when it does.
`scripts/test-setup-guide.sh` tests these checks, and the validator runs them.

## How it is laid out

```
lid-extension.yaml          the extension: name, title, its setup guide, its integrations, its hooks files
setup.md                    the setup guide (served to people and to Lid's setup agent)
integrations/github.yaml    the integration: parameters, credential slot, files, scripts, MCP, instructions
hooks/github.yaml           the hooks declaration: signature, component, registration, event types + schemas
hooks/component/            the hooks component crate (register/unregister/status/list_targets); see its README
wit/hooks/                  vendored lid:hooks-component WIT (lid-extensions owns it; scripts/check-wit.sh)
tools/componentize/         wraps the component's core wasm into a component (scripts/build-component.sh)
files/                      file contents, inlined into the manifest at build (`source:`)
scripts/git-setup.sh        the boot script (git's credential helper and identity)
schemas/                    vendored JSON Schemas (see below)
scripts/validate.py, lint.sh  what CI runs
```

Notes on the files:

- Files are written on every boot, so each is a whole valid file. `{{credentials.github}}`
  becomes the sandbox's stand-in value when the file is written.
- `hosts.yml` uses the multi-account layout (`users:` plus `user:` and `oauth_token:`) that
  `gh` 2.40 and later read. The older flat layout makes `gh` call the API to migrate the file
  on first use. The login under `users:` is a label (`lid`); `gh` does not check it against
  the token. Checked with `gh` 2.98; the sandbox image installs 2.105.
- Turning `git` off later does not remove the files written while it was on: they stay in
  sandboxes that already have them.
- The script sets git's credential helper, `user.name` and `user.email` only when each is
  unset, or when an earlier run of the script set them (it records that as `git config
  --global lid.owner lid-github`). If something else already set one, the script fails and
  names the setting ("git's user.name is already set by something else; not changing it"),
  and changes nothing. A changed name or email on the same instance still updates them, and
  running it on every boot changes nothing. The marker is the same for every instance, since
  a profile attaches at most one GitHub instance. The name and email go through
  `{{params.x | shell}}`, so they are quoted for the shell.

## For extension authors

The format (manifest, parameters, credential slots, templates, `when`, validation, how Lid
builds and pins an extension) is specified in
[`docs/extensions.md` in lid-system-docs](https://github.com/heylid/lid-system-docs/blob/main/docs/extensions.md).
This repository is a worked example of it.

## Development

CI (`.github/workflows/ci.yml`) validates the manifests against the JSON Schemas, runs
[shellcheck](https://www.shellcheck.net/) on the scripts, runs `scripts/test.sh`, and builds
and tests the hooks component. Run the lint locally with
`scripts/lint.sh`, the script's tests with `scripts/test.sh`, and the schema check with `pip install jsonschema pyyaml` and
`python3 -I scripts/validate.py`. For the component: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` (and the same with
`--target wasm32-unknown-unknown -p lid-github-hooks`), `cargo test --workspace --locked`
(unit tests against a fake GitHub provider; no network, no secrets), and
`scripts/build-component.sh` to build `dist/github.wasm`. The toolchain is pinned in
`rust-toolchain.toml`.

The schemas belong to lid-profiles, which is private, so copies are vendored in `schemas/`
(see [`schemas/README.md`](schemas/README.md)); the schema job fails if they are missing.
Re-vendor them whenever lid-profiles' schemas change, and update the commit named there.
`validate.py` checks less than lid-profiles' build does: it checks the JSON Schema and that
`source` files exist, but not the templates (unknown parameters or slots), `when`, the
credential rules or the size limits. A manifest that passes CI can still be refused by the
build.

A change to a parameter, a slot or an integration's name is a breaking change to every Lid
organization using the extension: Lid refuses to pin it without a migration.

## License

MIT, see [`LICENSE`](LICENSE).
