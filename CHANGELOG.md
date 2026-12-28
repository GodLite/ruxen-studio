# Changelog

## Unreleased — first Ruxen source preview

Based on rustudio v0.11.4. This is a source snapshot, not an installed or certified release.

### Added
- Native OAuth 2.0 PKCE profile flow, optional separately consented universe:read metadata and latest config revision.
- Experimental direct official API GET for a published place, with separate broader consent, exact universe/place checks, bounded local RBXL download and no overwrite. Nine additional focused tests; no live account proof.
- Restricted Rust local automation CLI with bounded hierarchy/script reads, guarded copy-on-write edits, passive import qualification and trusted multi-client simulation.
- Focused editor motion: tab selection/hover, reduced-motion setting and idle repaint guard. Ten actual egui tests and one CPU mesh fixture; full native integration remains pending.
- Native local import and exact placed-GLB readback for embedded mesh/PBR payloads, with separate synthetic test fixture and never-overwrite output.
- Separate local test profile, focused account tests, synthetic two-client fixture and guarded portable Windows build instructions.
- Compatibility register, contribution process and source-only CI.

### Changed
- Disabled old native cookie/Quick Login constructors, web-relay account flow and upstream updater in this preview.
- Default native local-content policy: no automatic Studio package or legacy sound downloads; retain local installed content, including bounded Windows discovery of an existing complete Studio directory. Do not equate this with a general network sandbox for arbitrary assets/plugins.
- Corrected the existing local multi-client MCP mode declaration, without enabling the general-purpose server automatically.
- Ruxen project identity, visible native title/welcome/account/About surfaces and original icon source/Windows icon resource. Existing technical executable and package names remain inherited pending the packaging migration.

### Known limits
- A live Roblox account has not been used in the verification suite. No shared production OAuth app, cloud publishing or live collaboration. Published place retrieval is experimental and tested only with local responses.
- Linux fixture behavior and isolated Rust tests are not proof of Windows GUI/runtime or general Roblox parity.
- UI motion, real-place fidelity, Windows distribution and performance optimization are in the roadmap, not claims about this source snapshot.

See [compatibility](docs/COMPATIBILITY.md) for evidence.
