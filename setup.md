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
| **Tokens (classic)** | The repositories belong to several owners, you are an outside or repository collaborator (not a member), you write to a public repository you don't own, or your organization doesn't allow fine-grained tokens. A classic token reaches every repository you can. |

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
   - **Administration**: Read and write, only if Lid should also receive events from a
     repository (see Webhooks): installing a webhook needs it, and the sandbox's `gh`
     permissions do not imply it
   - With the MCP server on, also **Issues** (Read and write to create or comment, Read-only to
     look) and **Actions** (Read-only)
6. Click **Generate token** and copy it into Lid's credential form.

If the owner is an organization that requires approval, the token is **pending** and can only
read public resources until an organization owner approves it.

## Classic token

1. Open <https://github.com/settings/tokens/new> (Settings, Developer settings, Personal access
   tokens, **Tokens (classic)**, Generate new token, **Generate new token (classic)**).
2. **Note**: for example `lid`. **Expiration**: choose one.
3. Scopes: **repo** (which on a repository you administer includes administering its
   webhooks; add **workflow** only to let the agent change `.github/workflows`).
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

## Webhooks (optional)

If you want Lid handlers to fire on GitHub events, press **Edit** beside **Repositories (N)**
on the instance's Webhooks panel: the modal lists the repositories already installed (remove
any), suggests the repositories your token administers for you to search and add, and still
takes a manual `owner/name`. **Save** presses **Install** with that set — nothing is installed
when you save settings: installation is that explicit press, per repository, and **Uninstall**
removes the webhooks Lid installed. Lid installs one
webhook per repository, for pull requests and issues, pointing at Lid's receiver; GitHub signs
each delivery and Lid verifies it before firing.

Installing a webhook needs a permission the sandbox's `gh` access does not imply: the token
must be able to **administer webhooks** in that repository.

- Fine-grained token: **Administration**: Read and write on that repository (add the
  repository under **Repository access** too). Contents/Pull requests access is not enough:
  a token that can push branches and open pull requests can still be refused here.
- Classic token: the **repo** scope on a repository you administer covers it.

Lid suggests repositories the token administers where GitHub exposes that; typing a repository
by hand always works. If Install reports `permission_denied`, add the permission above (for a
fine-grained token, also make sure that repository is selected and, for an organization, that
the token has been approved). If it reports `not_found`, check the spelling is `owner/name`
and that the token covers that repository. Re-running Install (Retry) after fixing the token
is safe.

## Failures

| What you see | Cause and fix |
|---|---|
| `gh` answers HTTP 401 (bad credentials), or git asks for a password or fails to authenticate | The token is wrong, expired or revoked. Create a new one and replace the credential. |
| `Repository not found` (404) on clone or push, for a repository you can open | The token doesn't cover that repository: for a fine-grained token, add the repository, or the resource owner is wrong. Or the token is still pending approval, or you are an outside or repository collaborator, who can use only a classic token. |
| A 403 saying the token can't access the resource | A fine-grained token lacks the permission. Add the one named by the call (Contents, Pull requests, Workflows, Issues or Actions) and save. |
| A push is refused with a permission-denied message | Contents is Read-only, or you have no write access to the repository. For a repository you don't own, fork it (or use a classic token). |
| A push that changes `.github/workflows` is refused because the token lacks the workflow scope | Add the `workflow` scope (classic) or **Workflows**: Read and write (fine-grained). |
| An error saying the resource is protected by organization SAML enforcement and the token must be granted access to the organization | Classic token: Settings, Developer settings, Personal access tokens, **Configure SSO** next to the token, **Authorize** the organization. For a fine-grained token, pick the organization as resource owner when creating it. |
| 403 naming the organization's token policy, or the organization missing from **Resource owner** | An organization owner restricts tokens (Organization settings, Personal access tokens, Settings). Ask an owner to allow the token type, or to approve the pending token (the policy **Require approval of fine-grained personal access tokens**, under Organization settings, Personal access tokens, Settings). An enterprise policy overrides the organization's. |
| The integration fails at boot: `git's user.name is already set by something else; not changing it` (or `credential.helper`, `user.email`) | The sandbox image or another integration already set git's identity or credential helper. Remove that setting, or turn the attachment's `git` off and sign in some other way. |
| MCP tools are missing or answer 403 | `mcp` is off, or the token lacks Issues or Actions. A fine-grained token covers one owner only. |
| Webhook Install reports `permission_denied` (403), though the agent can push and open pull requests | Webhook administration is separate from `gh` access: a fine-grained token needs **Administration**: Read and write on that repository (and the repository selected under Repository access); a classic token needs **repo** on a repository you administer. Fix the token, then press Retry. |
| Webhook Install reports `not_found` (404) for a repository you can open | The name is not `owner/name`, or the token does not cover that repository (fine-grained: add it under Repository access, with the right resource owner; or it is still pending approval). |
| A handler on `github.pull_request`/`github.issues` never fires, though the webhook shows installed | Check the repository is in Webhook repositories and Install succeeded for it, and that the event is a pull request or issue event (comments are `issue_comment`, a different event). Deliveries Lid cannot verify are refused without firing. |

Sources: [Setting a personal access token policy for your organization](https://docs.github.com/en/organizations/managing-programmatic-access-to-your-organization/setting-a-personal-access-token-policy-for-your-organization),
[Authorizing a personal access token for use with SAML single sign-on](https://docs.github.com/en/enterprise-cloud@latest/authentication/authenticating-with-saml-single-sign-on/authorizing-a-personal-access-token-for-use-with-saml-single-sign-on),
[Permissions required for fine-grained personal access tokens](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens),
[GitHub's remote MCP server](https://github.com/github/github-mcp-server/blob/main/docs/remote-server.md).
GitHub's error wording varies, so this table describes symptoms.
