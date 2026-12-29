# Published-place snapshots (experimental)

Ruxen Studio can request a **copy of a published place**, not a cloud editing session. It does not retrieve unpublished Team Create changes, open the copy automatically, run scripts, save to Roblox, or publish. Roblox Studio and Open Cloud are Roblox products; this independent editor is not endorsed by Roblox.

## Using it

1. Register a native/public OAuth client with Roblox Creator Hub using the callback shown in the account pane. Use the public client ID only. Never provide a Roblox password, session cookie, client secret, or API key. The account grant exists only in this editor process. After restart, sign in again. If experience access expires while the profile remains signed in, choose **Reauthorize experience access** in the Account pane and explicitly consent on Roblox to the same previously granted permissions. Then choose **Load experience** again; your typed Universe/Place IDs remain. Renewal does not add snapshot permission and never retains a refresh token.
2. In **Roblox account**, select **Read experience details**, and, only if needed, **Also allow published-place snapshots**. The second checkbox is off by default. It requests the broader Roblox permission `legacy-asset:manage` alongside `universe:read` and profile access. This editor implements only GET for delivery; the token permission itself is broader. Deny this permission for profile or metadata-only use.
3. Sign in directly on Roblox, select the experience you are permitted to access, then enter its universe ID and choose **Load experience**. In the loaded experience enter its **place ID**, choose **Choose folder and download a copy**, and select an existing private local folder you control. Do not select a drive root, network location or symlink/junction.
4. A successful request shows a new `.rbxl` file, byte count and SHA-256. A successful file is a published snapshot; it is not guaranteed to match a running session or unpublished draft. Read or review imported scripts before Play. Sign-out/cancel stops an unfinished download before commit; a previously saved snapshot remains in your chosen folder. A filesystem or device crash may leave an incomplete hidden staging file.

## Integration guarantees and limits

- Scoped config-history access is checked first for the selected universe. The response is used only as a gate, never as place content. A public universe/place metadata response alone is not proof of authorization. If this account or group cannot use config history the workflow fails closed even when other Studio access works.
- [Open Cloud Get Place](https://create.roblox.com/docs/cloud/reference/features/places.md): the returned place resource must match the exact selected universe/place ID pair. [Roblox Asset Delivery](https://create.roblox.com/docs/cloud/reference/features/assets.md) returns a temporary `location`; the editor requests the place by that exact ID with expected type `Place`. [Roblox scope reference](https://create.roblox.com/docs/cloud/reference/scopes.md) documents `legacy-asset:manage`.
- Only the API calls receive the bearer. A separate unsigned request fetches data over direct HTTPS from `rbxcdn.com` or its subdomains, without cookies, proxies, cross-host redirects, or persisted CDN URLs. A future change of Roblox's CDN may require an editor update. Debug/trace transport logging is incompatible with account access.
- The downloaded body is capped at **64 MiB after HTTP decoding**. The binary envelope, chunk bounds and terminal marker must match RBXL; XML, HTML, truncation and excessive declared sizes are rejected. This is format screening, **not** a script audit or a guarantee of playability. The new name is generated locally and committed without replacing existing files. Folder permissions and trusted local disk ownership are the user's responsibility.
- Asset delivery is subject to Roblox application/account/group rights. It does not grant new access. If Roblox declines, does not return a supported published place, or you need your unpublished draft, use Roblox Studio's **Download a Copy / Save to File** and open the local copy. No alternative session-cookie endpoint is used.
- Offline tests cover the actual editor pane and transport/store code with test data, not a live preview of an owner's account. Owner app registration, consent and one real authorized end-to-end transfer are needed before calling this integration verified live.

## Test

```sh
cargo test --locked --manifest-path qa/direct-profile/Cargo.toml
```
