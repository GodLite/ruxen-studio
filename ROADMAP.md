# Roadmap

The order reflects risk and creator value. These are goals, not promised dates or capacities.

## P0 — Make the local workflow dependable
- [ ] Build the complete native editor on Windows x64 MSVC; test startup, account-skipped path, open/save/reopen, error reporting, clean exit and separate local test runtime.
- [ ] Prove copy fidelity for representative, rights-cleared public fixtures. Save as a new version, compare object identities/properties/scripts, reopen and run focused behavioral tests.
- [ ] Publish a reproducible native build plus checksum, source commit, changelog, dependency/license notices and rollback instructions after runtime checks.
- [ ] Validate official OAuth consent in an owner-controlled test app, without shared client secrets. Test denied/expired grants and account sign-out; separately verify one authorized published-place snapshot transfer.
- [ ] Establish a reproducible Linux and Windows performance harness; compare p50/p95/p99 frame times, working set and idle repaint against the same source fixture. Investigate headless lightgrid blocking (see [compatibility](docs/COMPATIBILITY.md)) before changing behavior.

## P1 — Grow a cohesive editor
- [ ] Consolidate editor actions and local automation into a typed Rust command registry, with an explicit permission boundary, undo/redo transactions and JSON schema. Keep arbitrary code execution and network write actions out of the default profile.
- [ ] Replace legacy Python QA/optional automation paths where they duplicate the native command pipeline. Preserve Python only as an optional test driver when useful.
- [x] Add focused editor tab/selection/hover motion with reduced-motion setting and component/idle tests.
- [ ] Verify the integrated motion in desktop panels, menus and drag interactions, keyboard navigation and reduced motion. Measure actual idle redraws.
- [x] Verify native self-contained GLB placement and embedded PBR readback on a synthetic fixture.
- [ ] Expand native import-format coverage and verify saved-model rendering, materials and placement in integrated desktop; distinguish local references from hosted Roblox asset IDs.
- [ ] Real multi-client coverage: replication, respawn, persistence fixtures and independent client state. Stop reliably and report test witnesses.

## P2 — Compatibility and measured performance
- [ ] Expand Luau service behavior and renderer/animation/physics conformance with reproducible tests.
- [ ] Add targeted animation blending, IK, pathfinding, GUI input, particles and video compatibility cases.
- [ ] Evaluate official Open Cloud operations individually, with explicit scopes and documented permission checks. No assumptions about undocumented live editing, publishing or collaboration.
- [ ] Evaluate desktop platform builds separately. Mobile/web deployment is out of scope until the native account and local workflow are stable.

## Always
Follow the [update policy](docs/UPDATE-POLICY.md), review security changes and upstream fixes, and keep the [compatibility matrix](docs/COMPATIBILITY.md) current. A public API name is not evidence that its behavior works.
