# Native local asset importer

The native Rust entry point is `rustudio agent-local`. The `rustudio-core` example
`agent_local` exposes the same dispatcher without building the desktop UI:

```sh
cargo build --locked -p rustudio-core --example agent_local
python3 tools/agent_local/verify_glb.py target/debug/examples/agent_local
```

The test driver generates original triangles and tiny embedded textures,
uses independent process invocations for import and readback, and needs
neither a user account nor an uploaded asset. Python is not a dependency of
the native importer.

## Project boundary

Set `RUSTUDIO_AGENT_WORKSPACE` to an absolute, private project directory.
Put source places in `places/` and trusted input files in `assets/`. Configuration
is supplied by the workspace owner, not by an asset. Inputs are bounded regular
files directly below these folders. Reparse points/symlinks and path traversal
are refused. This is a local authoring tool for trusted project files, not a
general-purpose parser sandbox.

```text
agent_local import    base.rbxl panel.glb model-v1.rbxl
agent_local import-at base.rbxl panel.glb 1.5 0 -2 model-v2.rbxl
agent_local asset-proof model-v2.rbxl panel
```

The first operation uses the upstream native file decoder. No disk directory
is provided for companion textures or buffers; use self-contained files.
The second is limited to a GLB that produces exactly one Model root. Its three
coordinates are the known **local placement in studs**, not a scale guess. It
preserves the source-relative mesh geometry, offsets each BasePart and stores
an explicit WorldPivot for the group. glTF vertices use the upstream unit
conversion of one meter = 1 / 0.28 studs. Verify final placement against the
actual scene before use. For one-primitive assets without a Model, use ordinary
import or supply an explicitly grouped source.

`asset-proof` reopens the serialized scene and checks each restored local mesh
and supported PBR map against its content hash. It returns dimensions, centers,
model pivot, triangle counts and content digests as JSON. Generated asset URIs
are embedded RuStudio data, not Roblox cloud IDs. Readback is not a rendering
benchmark, a Windows runtime test or a Roblox platform compatibility claim.

Each successful mutation creates a **new** place file. Existing places are
never overwritten. Publishing the result or granting cloud permissions is not
part of this workflow. On failure, see the nonzero exit code and JSON error.
