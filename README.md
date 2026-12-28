<div align="center">
  <img src="docs/branding/ruxen.svg" alt="Ruxen Studio" width="112" height="112">
  <h1>Ruxen Studio</h1>
  <p><strong>A native, open-source editor for Roblox place files, built around Rust.</strong></p>
  <p><a href="#get-started">Get started</a> · <a href="docs/COMPATIBILITY.md">Compatibility</a> · <a href="ROADMAP.md">Roadmap</a> · <a href="CONTRIBUTING.md">Contribute</a></p>
  <p><strong>Source preview · Alpha · GPL-3.0-only</strong></p>
</div>

Ruxen is an independent fork of [rustudio](https://github.com/rustudio-org/rustudio). Our goal is a responsive desktop workspace where you can build, inspect, edit and test a Roblox-format project locally, with the same deliberate operations available to creators and automation tools.

We believe a fast editor should also be predictable: meaningful compatibility tests, explicit account permissions, copy-on-write edits and a clear separation between local experiments and public game releases.

> **Early development.** This is a source preview, not a feature-complete replacement for Roblox Studio. No Ruxen-specific Windows runtime, installer, live Roblox sign-in or performance certification is claimed yet. Keep your original places and use the official Roblox Studio for production publishing and features not supported here.

## What is here today?

| Capability | Current evidence |
| --- | --- |
| Local place/model editing | Native editor and Rust serialization for Roblox formats. Native self-contained GLB import/placement plus local mesh and PBR payload readback on a synthetic fixture; broader round-trip coverage incomplete. |
| Local server + clients | Two distinct client identities exchanged RemoteEvents with the server and reached a verified EndTest on a synthetic fixture in Linux. Independent simulator, not official Roblox clients. |
| Rust automation CLI | Inspect hierarchy, read scripts, save guarded script edits to a new file, qualify passive imports, run trusted local multiplayer tests. JSON results; no Python required for these operations. |
| Direct account sign-in | OAuth 2.0 PKCE profile flow with explicit consent and no cookie import or relay. Focused protocol/UI tests with local test endpoints; live account consent not yet verified. |
| Experience metadata | Optional universe:read grant for official metadata and latest config revision read. No cloud place editing, publish or Team Create provided by this flow. |
| Published-place copy (experimental) | Optional broader legacy-asset:manage consent; official API GET for a published .rbxl, new local file only, bounded format screening and SHA-256. Tested with local responses, not a live account. No unpublished drafts. |
| Rendering and editor panels | Based on upstream egui, wgpu, Luau and physics integration. Focused native tab/selection/hover motion with reduced-motion option; component tests, not whole-editor visual parity. |
| Desktop distribution | Source and guarded Windows build script, not a verified Ruxen release binary. Web/proxy distribution is disabled for this preview. |

See the [compatibility matrix](docs/COMPATIBILITY.md) and [verification receipts](docs/VERIFICATION.md) for what has actually been exercised and what remains missing. Read the [account security model](docs/OPEN_CLOUD_LOGIN.md) before signing in. An owner-controlled Roblox OAuth app must be registered and consent granted. [Published-place copies](docs/OPEN_CLOUD_SNAPSHOTS.md) are optional and require a broader permission; leave it off unless needed.

## Get started

### Build a local copy

Clone this repository, then use Rust stable (including Cargo), a supported native compiler and the platform build dependencies. On Linux, the baseline build uses pkg-config, libasound2-dev and libudev-dev. On Windows, use an x64 MSVC Developer PowerShell with C++ Build Tools, Windows SDK and the x86_64-pc-windows-msvc Rust toolchain.

    git clone https://github.com/GodLite/ruxen-studio.git
    cd ruxen-studio
    cargo build --locked --release -p rustudio --bin rustudio
    cargo build --locked --release --manifest-path tools/rustudio-local-agent/Cargo.toml

The source now uses the Ruxen Studio visible title and a distinct native icon; the binary/package names remain **rustudio** and **rustudio-local-agent** for compatibility. Broader installer and package identity changes remain future work.

On Windows the safer first-build path is:

    .\tools\windows\build-direct-profile.ps1

It stages a new portable folder, includes the separate local-only test binary and records SHA-256 checksums. It neither installs the editor nor changes the Windows shell or starts an application. Follow the [build and rollback guide](docs/OPEN_CLOUD_LOGIN.md). The build's success does not replace a runtime smoke test.

This native preview uses locally available Studio content and will not automatically install Studio content or fetch the legacy death sound. See [the local content policy](docs/COMPATIBILITY.md). Missing built-in resources may affect fidelity. On Windows, local-content discovery now selects an existing complete installation in the active profile; a trusted local folder can also be selected through RUSTUDIO_STUDIO_DIR. The discovery module passed synthetic checks and a Windows cross-link; actual native runtime remains pending.

On Linux, build first and open a **copy** of a trusted local place. Do not start a live Roblox session. No account is needed to edit local files. The [local automation guide](docs/LOCAL_AUTOMATION.md) explains how to set up a restricted project directory and run a test fixture.

### Tests

    cargo test --locked --manifest-path qa/direct-profile/Cargo.toml
    cargo test --locked --manifest-path tools/rustudio-local-agent/Cargo.toml
    cargo test --locked --manifest-path qa/ux-motion/Cargo.toml
    cargo test --locked -p rustudio-account --lib direct_oauth_guards

The OAuth harness uses loopback test endpoints, not your account. Motion tests use the actual egui components and mesh fixtures; they are not native editor captures. The separate Linux engine test driver is documented in [local automation](docs/LOCAL_AUTOMATION.md).

There are no verified, signed Ruxen binary releases at this stage. When we start distributing builds, releases will state their exact source commit, tested targets and SHA-256 checksums. Do not substitute an upstream release binary and call it a Ruxen build.

## Where the project is going

- **One explicit command surface:** interactive editing and local tools should use the same validated Rust operations; stable JSON contracts and undoable transactions are the next step.
- **Reliable local game development:** preserve unknown place data, improve import/export fidelity, and test player/client lifecycles against real reproducible fixtures.
- **Responsive interface:** clear layout, purposeful motion, reduced-motion support and measurable idle/frame costs.
- **Compatibility that can be proven:** follow public Roblox release notes and API changes, reproduce expected behavior with focused tests, and record gaps rather than promise full parity.

## Build with us

Interested in Rust, game engines, Luau, editor UX, testing or docs? Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the [roadmap](ROADMAP.md). Small, reproducible compatibility reports and tests are valuable contributions.

Report security problems privately using [SECURITY.md](SECURITY.md). Do not share real account credentials, private game projects or user data in issues.

## Origins and license

Ruxen Studio is a modified, independent fork of [rustudio v0.11.4](https://github.com/rustudio-org/rustudio/tree/v0.11.4), based on commit [db1f50f](https://github.com/rustudio-org/rustudio/commit/db1f50fe04122b291e009fc3f898bcf535b52cac). Original authors and credits remain intact; see [NOTICE](NOTICE.md), [CREDITS](CREDITS.md) and the [GPL-3.0-only license](LICENSE). Ruxen is not endorsed by Roblox or the upstream Rustudio project. Roblox and Roblox Studio are their respective owners' trademarks. Roblox functionality and content remain subject to their own terms.
