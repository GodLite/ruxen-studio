# Compatibility register — source preview

This fork has not established Roblox Studio parity. The baseline is the public rustudio v0.11.4 source at db1f50f and its independently implemented editor/runtime. The following statuses distinguish actual tests from source inheritance.

| Area | Status | What is demonstrated / next acceptance |
| --- | --- | --- |
| Place/model editing and serialization | Partial | Upstream native formats and editor; a passive model was qualified into a binary place on a small fixture, reopened with expected hierarchy and source checks. Broader terrain, packages, unknown-property and real-place round trips are pending. |
| CLI hierarchy/script operations | Focused tests | Guarded local reads and edits, hash match, no overwrite, refusal of active imports, traversal and wrong test marker. Tests on fixture and stock Linux engine; full fork integration still requires a native runtime build. |
| Local multiplayer | Focused tests | One Linux server and distinct local clients -1/-2 produced four client/server witnesses, exact EndTest, clean Stop, zero errors/warnings. Not independent official Roblox processes, live networking or full replication parity. |
| Editor UI, viewport, Explorer, Properties, Script Editor | Inherited/partial | Native upstream implementation; focused editor motion with ten actual egui tests, including 1,000 component idle frames with zero new motion repaint requests. Ruxen Windows interaction and visual regressions not yet verified. |
| Authentication | Focused tests | Nineteen isolated Rust account/UI/PKCE and snapshot tests passed, including state, loopback callback, scopes and rejection. Real browser consent and actual signed-in account not verified. |
| Experience and config metadata | Focused tests | Official documented read-only operations implemented; mocked local responses verified successful and rejected cases. No live cloud request proof. |
| Published-place snapshot | Experimental/focused tests | Optional broader asset permission, separate consent, scoped config and exact universe/place check, direct unsigned CDN fetch, bounded RBXL screening, no overwrite. Tested against local fixtures, not a live Roblox transfer. A stored version is not a live collaborative document. |
| Cloud save, publish, live Team Create | Not supported | This direct-account profile intentionally does not expose them. |
| GLB/OBJ/FBX, PBR assets, media | Focused GLB/partial | Native self-contained GLB import/placement: two MeshParts and six local payloads, explicit pivot (2,3,4), unchanged script source verified using synthetic data. Embedded local GLB references are not hosted Roblox asset IDs. Wider formats and native visual fidelity remain pending. |
| Skinned GLB/glTF | Focused CPU renderer test | Native preserved single-skeleton subset: synthetic Rig54 retains 54 joints, 2 material primitives and v4 skin weights; CPU renderer deforms both after save/reopen with exact known pose oracle. Unsupported bind/weight layouts reject instead of static fallback. [Scope and validation](GLTF_SKIN_IMPORT.md). GPU, embedded-clip playback and real rig import not yet verified. |
| Animation/IK, pathfinding, physics | Inherited with gaps | Exact animation graph/state, IK, slope and cache/path edge cases need behavioral checks. An API member name does not prove its semantics. |
| GUI input, particles, video | Inherited with gaps | Touch capabilities, particle Detail/Warp behavior and Windows VideoFrame decode need focused compatibility work. |
| MCP and agent integration | Partial/off by default | Inherited MCP command declarations include powerful actions and require separate authorization. Primary local CLI has a small explicit operation set. One shared command registry is a roadmap goal, not current architecture. |
| Linux/Windows/macOS/mobile/Web | Mixed | Linux stock engine fixture and isolated Rust tests only. A complete Ruxen native Windows build/run, graphical performance, macOS and mobile verification are pending; web relay profile is disabled. |

## API lookup is not behavioral parity

A stock Linux v0.11.4 run against the public 0.750.0.7502041 API dump reported the following registered members (not all members were invoked; stubs count):

| Member kind | Indexed / listed |
| --- | ---: |
| Functions | 1,796 / 1,872 |
| Properties | 2,688 / 2,913 |
| Events | 361 / 415 |
| Callbacks | 9 / 13 |

These figures are a lookup inventory, not a compatibility percentage. Known factory behavior can also produce false negatives. Semantic conformance requires per-member or feature tests. New Creator Hub releases must not be conflated with this pinned dump.

## Initial performance baseline (not a Ruxen improvement)

Stock pinned Linux executable, public script-free control fixture, signed out, no render or UI. One measured run per configuration on a shared cloud host with variable load, fixed 60 Hz simulation, 240 frames. These are diagnostic samples, not GPU benchmarks or Windows results.

| Run | Frame p50 | Frame p99 | Maximum | Sampled peak RSS |
| --- | ---: | ---: | ---: | ---: |
| 1 client | 7.480 ms | 307.633 ms | 1,318.743 ms | 259.9 MiB |
| 2 clients | 6.358 ms | 752.341 ms | 1,934.180 ms | 260.9 MiB |

A separate profiled two-client run found headless lighting work consuming 1,465.535 ms of a 1,478.067 ms slow frame; the same path consumed 918.207 ms of a 925.245 ms frame. The preliminary source trace is from frame_lighting_opts to sync_lightgrid, where fixed-step mode can wait for a worker result even with rendering disabled. Wall-clock profiling in a separate run was much less affected (p99 31.816 ms; max 84.579 ms). This is a candidate for investigation, not proof of a performance fix. Verify correctness and controlled A/B comparisons before removing headless work.

For upcoming changes record the build, fixture checksum, OS/hardware, mode, warmup, sample count, p50/p95/p99, max, RSS and failures. GUI acceptance also needs idle CPU/GPU and repaint counts. Use the same setup before and after a patch.

## Evidence scope

The initial source preview combines isolated Rust tests and a Linux stock-runtime fixture; it does not yet include a completed native GUI build, real account or owner project test. We will update this document when corresponding reproducible tests pass. See [update policy](UPDATE-POLICY.md).

### Studio built-ins (native)

Use the content folders from an existing, authorized local Roblox Studio installation. If automatic detection misses it, set `RUSTUDIO_STUDIO_DIR` to its root. Ruxen does not install or backfill Studio deployments, download a classic death sound, or convert missing built-in paths into remote asset IDs. With no local content, the local editor and its fallbacks remain available; some visuals, audio and CoreScripts will be absent. The legacy `--install-studio-content` flag now returns an explanatory error. This rule concerns built-ins: explicit Open Cloud account/snapshot requests are separate, and Play tests still require the documented outbound block.
