# Verification receipts

These are concrete development observations, not claims about a compiled public release. The tests use small, synthetic fixtures and isolated local endpoints.

## Account and published-place copy — focused Rust tests

Reproduction from the repository root:

    cargo test --locked --manifest-path qa/direct-profile/Cargo.toml

The focused R02 harness compiled the actual account panel and OAuth/snapshot modules with the vendored UI/network dependencies. Linux x86_64: **19 passed, 0 failed, 0 ignored**.

Coverage:
- PKCE S256 vector, callback contract, state and cancellation, invalid client IDs, direct authorize URL.
- Restricted token exchange headers without client secret; exact opted-in universe read and scope handling; denied account, metadata and config-history gates.
- Separate permission for published-place copies, with missing/denied grant and universe/place mismatch refusal.
- HTTPS CDN validation, cross-host/redirect refusal, API bearer separation, exact bytes plus SHA-256.
- Bounded size/format screening, invalid/truncated/HTML/oversized chunks, cancellation and no partial commit, no overwrite, symlink/root rejection.
- Actual egui account pane rendering, including separate snapshot controls.

These tests use local responses, not a live Roblox account. A real user-controlled OAuth login, consent, permitted retrieval and a whole native Windows build/run remain unverified.

## Native local CLI — actual Linux end-to-end fixture

Native CLI v0.2.0 against stock public rustudio v0.11.4 Linux x86_64, separate signed-out local test runtime. The development test driver creates a temporary private workspace:

    python3 tools/rustudio-local-agent/verify_cli.py /absolute/path/to/rustudio-local-agent /absolute/path/to/rustudio

The two-client synthetic fixture verifies that clients with IDs -1 and -2 each send a RemoteEvent and the server observes both distinct identities. EndTest returns the exact marker, Stop succeeds, and error/warning count is 0. This is the independent local runtime, not official Roblox processes.

The same run qualified a passive model into a new binary place and reopened its exact hierarchy, verified existing script sources, rejected output overwrite, invalid active/linked imports, wrong test marker, path traversal and symlink; script edit required opt-in and matching SHA-256; original place remained untouched. One observed qualify run took 6.86 s and a native reopen 0.127 s on the sample cloud host. These are fixture observations, not a general performance guarantee.

Fixture identifiers (public source):
- two_clients.rbxlx: 92dd0ac0c92ca456003a0522ae2d11de57ca8ab0a71b633b9d22928924993c75
- inspection_cover.rbxmx: d032c02090c91cb1ae2c992157712f0de9709c50e616ce4a91fb31f55b537557

## Native local-content policy — focused transport tripwire

The production local-content module was compiled without cfg(test) and executed twice: local Studio content present and absent. With no environment opt-in, a transport tripwire that would panic on network client creation remained untouched. Repeated startup/resume hooks, the legacy sound hook and CLI install refusal completed without changing either test directory. Two additional focused unit tests are included in the source; a full core suite and native Windows GUI have not yet been claimed.

## Editor motion — actual egui component tests

    cargo test --locked --manifest-path qa/ux-motion/Cargo.toml

Vendor egui/epaint 0.36.2, Rust 1.101.0: ten focused tests passed (finite transitions, reversal, frame-rate sampling, reduced motion/time reset, marker resizing and visibility, actual pointer events, production strip directions/import and clipping), plus one optional actual mesh fixture export. A 1,000-frame forced component idle test caused zero new motion repaint requests; backend delay stayed MAX for every frame. This is not a measurement of full-app idle CPU/GPU, desktop FPS or native integration. A CPU-rasterized fixture was visually inspected, not a desktop screenshot.

## Native GLB import — independent process/readback fixture

    cargo build --locked -p rustudio-core --example agent_local
    python3 tools/agent_local/verify_glb.py target/debug/examples/agent_local

A generated, self-contained public fixture was imported by the native Rust decoder and reopened in a separate process: two MeshParts, six embedded content payloads, exact requested pivot (2, 3, 4), preserved original Luau Source. No external textures, credentials or uploaded assets. This verifies the representation and serialization on the tested fixture, not rendering or the integrated Windows GUI. The Python script generates the fixture and drives checks; native import itself is Rust.

## Product identity

The native title/caption, welcome and About surfaces now identify Ruxen Studio and retain original rustudio attribution. The original repository-native SVG was converted to a 256×256 RGBA PNG and a seven-resolution (16–256) Windows ICO; both decoded successfully in the asset check. Technical package, protocol and profile identifiers remain unchanged. Rust syntax parsed successfully for all nine changed Rust files. Actual native window rendering and updated full-build title tests are pending in the Windows acceptance run.

## Existing local Studio content — Windows discovery

The separate production discovery module passed two Linux tests on synthetic Windows-style installation trees: invalid program/Player-only or incomplete directory, reparse alias, missing executable, freshest complete installation and fallback. The same module cross-linked as PE32+ AMD64. Discovery uses only the active profile's installation directory or the explicitly selected local content; it neither installs Studio nor searches account files. A real Windows installation/runtime test remains pending.

## Release acceptance

Each distributed binary must identify its exact source commit, target, toolchain, checksum, test results and known limitations. A typecheck, isolated harness or stock upstream engine test does not alone validate the complete fork runtime. Account consent, cloud authorization and publication are distinct from source-build checks.

Performance observations are recorded separately in [compatibility](COMPATIBILITY.md), with mode, limitations and the initial hotspot investigation.
