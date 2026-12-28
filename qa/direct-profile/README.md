# Focused verification
From the patched repository root:
- cargo test --manifest-path qa/direct-profile/Cargo.toml --locked
- cargo test --locked -p rustudio-account --lib direct_oauth_guards
- cargo test --locked -p rustudio --lib opencloud_
- cargo build --locked --release -p rustudio --bin rustudio -j 1

The first command compiles the **actual** two editor modules and their actual vendored egui/rustls. It requires an available local TCP port 43821 for one callback test. Local mocked token/userinfo services are on ephemeral IPv4 loopback ports; no public endpoint, account or real credential is used. It exercises request generation, official endpoint/permissions, PKCE standard test vector, accepted, rejected and cancelled callbacks, failure handling the opt-in experience scope, authenticated GET of an authorized universe, wrong-ID/permission refusal, separately consented published-place snapshot GET and bounded local store/format checks, and the text painted by the native account pane. The second command exercises the disabled native legacy constructors without accessing a credential; the third and fourth test/build the additionally linked editor. For Windows use the provided guarded script. Results from one build are not evidence of another.

The upstream test suite contains cookie-session behavior tests, including integration tests requiring actual accounts. Cookie-session functionality is intentionally incompatible and unavailable here. Never run real-account tests or use account material for these checks.
