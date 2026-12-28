# Security

## Supported scope

This repository is an early source preview, not a supported production release. The maintained preview branch is the place to propose fixes. Keep originals of your projects and do not load untrusted scripts, models or plugins. The guarded local test runner is not a general-purpose sandbox.

## Report privately

Use the repository's **Security → Report a vulnerability** option if private vulnerability reporting is enabled. If it is unavailable, contact a maintainer through an established private channel to arrange a secure report; do not post exploit details, account identifiers, tokens or private projects in a public issue.

Please provide the affected commit, platform, impact and a minimal synthetic reproduction. Redact all credentials and personal information. Allow time for investigation and coordinated disclosure.

## Account boundaries

The direct-account preview uses the official Roblox OAuth endpoints with PKCE and an explicit, optional read-only experience scope. Experimental published-place retrieval requests the separately optional, broader legacy-asset:manage permission; the editor only implements GET for this flow, but the token scope itself is broader. Leave it off for identity/metadata-only use. It will not request passwords, browser cookies, API keys or a client secret. A user-controlled OAuth app and Roblox consent are separate actions; no live account test is needed for routine contributions. Do not request broader scopes to work around an access denial.

## Development and distribution

We prefer least privilege, source and locked dependencies, read-only PR checks, explicit test authorization, and release checksums. A checksum verifies bytes, not publisher identity or security; only use releases from the maintained repository. No production security certification is implied by these controls.
