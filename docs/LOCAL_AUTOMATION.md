# Restricted local automation

The native Rust tool **rustudio-local-agent** is the core local automation path in this source preview. It emits JSON, calls the known local Rust editor for serialization/simulation and deliberately does not implement cloud writes, generic shell execution or account access.

## Prepare a safe workspace

Create an ordinary, private project directory with subdirectories places, assets and scripts. Copy a trusted local Roblox place into places; keep the original immutable elsewhere. Use an absolute directory path and an absolute executable path for a separate, local-test-only editor. The code refuses whole-drive roots, symlinks/reparse points, unexpected extensions, traversal and overwrites. Keep exclusive control of the workspace while editing. Files are bounded; do not shrink or change your only copy merely to satisfy the limit.

Set RUSTUDIO_AGENT_WORKSPACE and RUSTUDIO_AGENT_TEST_BINARY to those two paths. On Windows the separate test binary must be built with the isolated profile support and have an already approved, effective outbound-block firewall rule; the tool checks it, never creates rules. The online account editor and the test copy must remain distinct. Linux x86_64 uses a restricted test child that blocks socket creation. This is not a general-purpose sandbox for untrusted code.

## Native tool operations

    rustudio-local-agent inspect scene.rbxlx
    rustudio-local-agent find scene.rbxlx Workspace/Example
    rustudio-local-agent get-source scene.rbxlx ServerScriptService/Example 1 40
    rustudio-local-agent set-source scene.rbxlx ServerScriptService/Example <old-sha256> edit.luau scene-02.rbxlx
    rustudio-local-agent play scene.rbxlx 2 12 MY_EXACT_TEST_MARKER
    rustudio-local-agent qualify scene.rbxlx cover.rbxmx scene-03.rbxl 2 12 MY_EXACT_TEST_MARKER

get-source returns bounded lines and the SHA-256 fingerprint. set-source requires RUSTUDIO_AGENT_EDIT_SCRIPTS=1, an exact old fingerprint and a UTF-8 Lua/Luau file in scripts. It creates a new file only and verifies resulting hierarchy/sources. It does not execute the script. Only approve script editing for the intended local workflow.

play requires an explicit, operator-selected entry mapping the exact file name to its SHA-256 in test-trust.json at the project root. Project scripts cannot authorize themselves. qualify checks a trusted base, accepts a separate passive .rbxmx from assets, verifies preservation and writes its new place only after the actual test returns the expected marker. A wrong marker, timeout, failure or existing output is a refusal, not a pass. Review the new file before treating it as a new trusted version.

The bundled synthetic two_clients fixture uses real local RemoteEvents and two distinct client IDs, with a specific EndTest marker. This tests the independent runtime; it does not emulate two official Roblox clients or prove visual/game-specific parity.

## Reproduce the Linux fixture

Build the editor and CLI as described in the README. With a trusted Linux x86_64 test executable and Python 3 (test driver only), run:

    python3 tools/rustudio-local-agent/verify_cli.py /absolute/path/to/rustudio-local-agent /absolute/path/to/rustudio

It creates a temporary isolated fixture workspace, checks import and reopen, script guards, test witnesses and rejection cases. The native CLI does not need Python in production. Windows test execution requires the separate outbound-block setup described above; do not disable the guard to obtain a passing test.

The optional legacy helpers in tools/agent_local are supplementary QA/format tools, not the primary command contract. Their Russian-language guide is retained. The preview also retains the inherited general-purpose MCP layer, disabled in the safe launcher; enabling it is a separate, trusted action.

## Native asset import

The editor also includes rustudio agent-local import / import-at / asset-proof. It uses its native Rust decoder/importer and independently reopens the serialized model to verify stored geometry/material content hashes, explicit placement and preserved source data. The separate tool is local, with copy-on-write output, not account access or cloud asset publication. See [native import](../tools/agent_local/NATIVE-IMPORT.md) for the public synthetic regression and exact command syntax.

## Start with an export

For an actual Roblox project, use official Studio's local Save to File/Download a Copy workflow. Preserve an immutable timestamped export and its hash. An old published copy may omit recent collaborative edits. Use the copy locally and validate real gameplay with project-specific tests; do not publish or overwrite the original from an automated fixture workflow.
