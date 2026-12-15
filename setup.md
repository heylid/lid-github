# Setting up GitHub for Lid

Lid signs `gh` and git in to GitHub with a **personal access token** (PAT) that you create on
github.com. Lid stores it as a credential; the sandbox never holds the token, only a stand-in
that Lid replaces on the way out to `github.com`, `api.github.com`, `uploads.github.com`,
`gist.github.com` and `api.githubcopilot.com`. Only github.com is supported, not GitHub
Enterprise Server.

The agent can do anything the token can. Give it the narrowest token that works.

## What Lid asks for

| Where | Name | What to enter |
|---|---|---|
| Credential slot | GitHub personal access token | The token, in Lid's credential form (never in the chat) |
| Integration | Git name (required) | The name on the agent's commits, for example `Ada Lovelace` or `Lid agent` |
| Integration | Git email (required) | The email on the agent's commits. Use a GitHub noreply address (`<id>+<user>@users.noreply.github.com`, shown under Settings, Emails) to keep a real one private |
| Attachment | `git` (default on) | Leave on: it signs `gh` and git in |
| Attachment | `mcp` (default off) | Turn on to give the agent GitHub's remote MCP server |

## Choose a token type

| Choose | When |
|---|---|
| **Fine-grained token** (recommended) | The repositories belong to one user or one organization. You can pick the repositories and permissions. |
| **Tokens (classic)** | The repositories belong to several owners, you work on a public repository you don't own, or your organization doesn't allow fine-grained tokens. A classic token reaches every repository you can. |

Sources: [Managing your personal access tokens](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens).

## Fine-grained token

1. Open <https://github.com/settings/personal-access-tokens/new> (Settings, Developer settings,
   Personal access tokens, Fine-grained tokens, **Generate new token**).
2. **Token name**: for example `lid`. **Expiration**: choose one. When it passes, Lid's GitHub
   stops working until you replace the token. An organization may cap the lifetime.
3. **Resource owner**: the user or the organization that owns the repositories. If the
   organization isn't listed, it blocks fine-grained tokens: use a classic token.
4. **Repository access**: **Only select repositories**, then pick the ones the agent works in.
5. **Permissions**, **Repository permissions**:
   - **Contents**: Read and write (clone, fetch, push a branch)
   - **Pull requests**: Read and write (open and update pull requests)
   - **Metadata**: Read-only (GitHub adds it itself)
   - **Workflows**: Read and write, only if the agent may change files under `.github/workflows`
   - With the MCP server on, also **Issues** (Read and write to create or comment, Read-only to
     look) and **Actions** (Read-only)
6. Click **Generate token** and copy it into Lid's credential form.

If the owner is an organization that requires approval, the token is **pending** and can only
read public resources until an organization owner approves it.

## Classic token

1. Open <https://github.com/settings/tokens/new> (Settings, Developer settings, Personal access
   tokens, **Tokens (classic)**, Generate new token, **Generate new token (classic)**).
2. **Note**: for example `lid`. **Expiration**: choose one.
3. Scopes: **repo**. Add **workflow** only to let the agent change `.github/workflows`.
4. Click **Generate token**.
5. If the organization uses SAML single sign-on, click **Configure SSO** next to the token and
   **Authorize** the organization (see Failures).

## Connect it

1. In Lid, create the GitHub credential from the integration's slot and paste the token. Lid
   shows the hosts it will be sent to.
2. Fill in Git name and Git email, and attach the integration to a profile.
3. Run the integration's test. It calls `GET https://api.github.com/user`, so it proves the
   token is valid and not expired. It does **not** prove the token can push to a repository: ask
   the agent to push a branch to a test repository to check that.

## Failures

| What you see | Cause and fix |
|---|---|
| `Bad credentials` or `HTTP 401` from `gh`, git asks for a password or `Authentication failed` | The token is wrong, expired or revoked. Create a new one and replace the credential. |
| `Repository not found` (404) on clone or push, for a repository you can open | The token doesn't cover that repository: for a fine-grained token, add the repository, or the resource owner is wrong. Or the token is still pending approval. |
| `Resource not accessible by personal access token` (403) | A fine-grained token lacks the permission. Add the one named by the call (Contents, Pull requests, Workflows, Issues or Actions) and save. |
| `Permission to <repo> denied`, push refused | Contents is Read-only, or you have no write access to the repository. For a repository you don't own, fork it (or use a classic token). |
| `refusing to allow a Personal Access Token to create or update workflow ... without workflow scope` | Add the `workflow` scope (classic) or **Workflows**: Read and write (fine-grained). |
| `Resource protected by organization SAML enforcement. You must grant your Personal Access token access to this organization.` | Classic token: Settings, Developer settings, Personal access tokens, **Configure SSO** next to the token, **Authorize** the organization. For a fine-grained token, pick the organization as resource owner when creating it. |
| 403 naming the organization's token policy, or the organization missing from **Resource owner** | An organization owner restricts tokens (Organization settings, Personal access tokens, Settings). Ask an owner to allow the token type, or to approve the pending token (**Require administrator approval**). An enterprise policy overrides the organization's. |
| The integration fails at boot: `git's user.name is already set by something else; not changing it` (or `credential.helper`, `user.email`) | The sandbox image or another integration already set git's identity or credential helper. Remove that setting, or turn the attachment's `git` off and sign in some other way. |
| MCP tools are missing or answer 403 | `mcp` is off, or the token lacks Issues or Actions. A fine-grained token covers one owner only. |

Sources: [Setting a personal access token policy for your organization](https://docs.github.com/en/organizations/managing-programmatic-access-to-your-organization/setting-a-personal-access-token-policy-for-your-organization),
[Authorizing a personal access token for use with SAML single sign-on](https://docs.github.com/en/enterprise-cloud@latest/authentication/authenticating-with-saml-single-sign-on/authorizing-a-personal-access-token-for-use-with-saml-single-sign-on),
[Permissions required for fine-grained personal access tokens](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens),
[GitHub's remote MCP server](https://github.com/github/github-mcp-server/blob/main/docs/remote-server.md).
Error wording is GitHub's and may differ.
