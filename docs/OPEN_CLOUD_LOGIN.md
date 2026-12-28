# Ruxen Studio — direct account profile

Independent fork of rustudio-org/rustudio v0.11.4, commit db1f50fe04122b291e009fc3f898bcf535b52cac (GPL-3.0-only). Use this document for this fork, not the upstream cookie or web relay instructions. It is not Roblox Studio and is not affiliated with Roblox. The web build is intentionally disabled.

## Start without an account
Skip sign-in during onboarding. Open a local .rbxl/.rbxlx or .rbxm/.rbxmx copy. Use Save As to a separate file for the first edit. A local file does not require Open Cloud credentials. Test gameplay locally; it is RuStudio's independent simulator, not proof of Roblox engine parity. An OAuth identity is *not* passed to Luau, plugins, asset loaders or Team Create.

## Official account and optional read-only experience access
In the owner's own **private** Roblox Creator Hub OAuth app, enable **openid** and **profile**. To enable the optional experience reader, also add **universe:read**. Register exactly **http://localhost:43821/rustudio/callback**. Roblox documents the localhost form for local development/testing. This build is not configured for a public distribution OAuth app. If an app is not registered, local editing still works. Do not copy a Roblox-owned or other app's ID. No client secret, API key, password, imported browser cookie or proxy address is needed in the app or chat.

Enter the app's public numeric client ID in the Account menu or welcome wizard (or pass the non-secret RUSTUDIO_OAUTH_CLIENT_ID to the process). Click **Sign in with Roblox**; use the normal external browser for consent. The client calls only the following endpoints for this flow:
- GET https://apis.roblox.com/oauth/v1/authorize (opened by the system browser; its own network/VPN settings still apply).
- POST https://apis.roblox.com/oauth/v1/token (the code, client ID, exact redirect URI and PKCE verifier).
- GET https://apis.roblox.com/oauth/v1/userinfo (Authorization: Bearer).
- Optional: GET https://apis.roblox.com/cloud/v2/universes/{universeId} (Bearer, universe:read). Choose **Read experience details** before consent, explicitly authorize the desired experience on Roblox, then enter its Universe ID in the Account pane and click **Load experience**. It displays the official name, owner resource, visibility and last update when returned. It never writes metadata, and it does not pretend a resource was returned on 401/403/404. A 403 can mean that the grant or group role does not allow access. Public metadata alone does not establish access to a private project. **Read latest config revision** makes a separate authenticated GET to the documented universe:read-protected InExperienceConfig revision history (one result, showing only version/time, not config values). Empty history and permission denial are distinct. See https://create.roblox.com/docs/cloud/reference/features/configs.md and https://create.roblox.com/docs/cloud/guides/configs.md.

The client reserves the IPv4 loopback callback before opening the browser, accepts a time-limited state-bound callback on the registered Host/path, uses PKCE S256, refuses HTTP redirects in the token/profile client and does not use a proxy. All failures produce a local generic error rather than logging the response/token. For a profile-only sign-in the token is discarded after userinfo. For an explicitly granted project read, the short-lived access token stays only in memory inside a typed read client; it is not exposed to project code, plugins or the UI. No ID or refresh token is retained. Reads stop after expiry (at most 15 minutes). Signing out discards the grant and clears the displayed data; it does not log the browser out or revoke a Roblox grant. To revoke the grant, use Roblox's connected-app settings. On a PC where direct access to Roblox is unavailable, the call may fail; there is deliberately no relay fallback.

## Hard limits
This version can read official cloud project metadata, not fetch place bytes or join Team Create or save/publish to Roblox. Roblox also documents Asset Delivery under the broader legacy-asset:manage scope. That permission is not included in the metadata consent. Do not equate any downloadable stored version with a live Team Create document. No publishing scopes or place credentials are requested or stored. The old native cookie/Quick Login constructors, cookie file/keyring reads, and stock updater are disabled. Upstream code for anonymous asset access and unrelated editor functions may still contact services: **this is not a network-isolated sandbox or a complete dependency audit**. Do not load plugins or scripts from unknown projects; use copies and trusted inputs. Registering a new app, authorizing it, or publishing to Roblox are separate owner actions.

## Windows build and rollback
In an x64 Developer PowerShell for Visual Studio (MSVC/C++ Build Tools, Windows SDK, Rust stable x86_64-pc-windows-msvc; tested compiler for the isolated Rust tests: 1.101.0), run tools/windows/build-direct-profile.ps1 on the patched source. Build on a drive with free space, one job, below-normal priority; the script builds an unregistered portable directory and never starts the editor or changes associations, PATH, the shell or the installed Roblox Studio. Cargo may need download access for locked crates not already cached. Do not substitute upstream rustudio.exe. The produced source-build binary has no Authenticode signature from Roblox or the upstream publisher. Run --help with a timeout before the first GUI launch, then use Open-RuStudio-Local.cmd to open a known local fixture. This launcher keeps the general-purpose upstream MCP server off without changing settings for any other editor, disables user add-ons and all plugins for the first runs and selects a portable asset cache; it does not change the system environment. Optional plugin-provided features remain off in this mode. No Windows GUI or live Roblox login is implied by unit tests.

Before applying an update, preserve this version under its own directory. To roll back a portable test stop that copy yourself and keep using the previous version. Moving this separate directory aside does not remove any saved places or affect Roblox Studio; transient app settings and caches may exist in the user's profile. Keep backups when opening real places; never test against the only working copy.

## Sources
- https://github.com/rustudio-org/rustudio/tree/v0.11.4
- https://create.roblox.com/docs/cloud/auth/oauth2-registration
- https://create.roblox.com/docs/cloud/auth/oauth2-develop
- https://create.roblox.com/docs/cloud/auth/oauth2-reference
- https://create.roblox.com/docs/cloud/reference/features/universes.md
- https://create.roblox.com/docs/cloud/reference/scopes.md
- https://create.roblox.com/docs/cloud/reference/features/assets.md

## Local automation and real project copies
The Rust local CLI supports inspect, find, get-source, set-source, play and qualify, with no Python runtime dependency. The optional Python utilities are supplemental. See [Local automation](LOCAL_AUTOMATION.md) for the approved workspace, copy-on-write inputs, separate trusted test executable, exact EndTest criterion and test isolation boundaries.

For an actual project, use the official Studio Save to File or Download a Copy method (https://create.roblox.com/docs/projects/place-files). Preserve an immutable timestamped export and hash, then edit a separate local copy. Do not publish or save to Roblox as a side effect of this workflow. A published version may not contain the latest Team Create edits. Use a project-specific test criterion; a successful fixture does not establish real-project compatibility.
