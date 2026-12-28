# Contributing to Ruxen

Welcome! We want focused changes that make the editor better for creators. You do not need a Roblox account to improve most of the editor.

## Find a change

1. Read the [roadmap](ROADMAP.md) and [compatibility matrix](docs/COMPATIBILITY.md).
2. Open or pick a focused issue. Describe expected and actual behavior, the source commit, operating system and a minimal **public, rights-cleared** fixture. For large changes, discuss the design before writing a large patch.
3. Fork the repository, use a small branch, and include tests. Explain any performance cost and how you measured it.
4. Open a pull request against the maintained branch. CI should pass, but CI alone is not evidence of visual or runtime parity.

## Local checks

Run the commands relevant to your change. Avoid heavy or real-account tests unless specifically needed and approved.

    cargo fmt --all -- --check
    cargo check --locked -p rustudio --bin rustudio
    cargo test --locked --manifest-path qa/direct-profile/Cargo.toml
    cargo test --locked --manifest-path tools/rustudio-local-agent/Cargo.toml
    cargo test --locked --manifest-path qa/ux-motion/Cargo.toml
    cargo test --locked -p rustudio-account --lib direct_oauth_guards

The local CLI's formatting is separate:

    cargo fmt --manifest-path tools/rustudio-local-agent/Cargo.toml -- --check

For a gameplay bug, prefer a minimal local fixture and a behavioral assertion, not a screenshot alone. For a UI bug, show before/after behavior with a small trusted sample and include keyboard/reduced-motion implications. For optimization, use comparable builds, scenes and settings; include frame-time distributions and memory, not just average FPS.

## Safety and scope

- Submit work you have rights to contribute under this repository's GPL-3.0-only license. Preserve existing notices and third-party attribution; identify new dependency licenses.
- Follow public APIs and documented or observable behavior; implement independently. Do not submit Roblox proprietary source, extracted private code/assets, leaked credentials or methods that evade authorization or security controls.
- Use synthetic identifiers and fixtures. Do not attach account tokens, screenshots with identifying data, private gameplay files or other people's unpublished work.
- Account, cloud write and automation permission changes deserve separate design/security review. Do not turn on powerful tooling by default.
- Inherited code is not blanket evidence of support. Mark verified, partial and unimplemented behavior honestly.

Security defects belong in the private channel described in [SECURITY.md](SECURITY.md). Please be respectful and follow the [code of conduct](CODE_OF_CONDUCT.md).

Thank you for helping establish a real, testable project.
