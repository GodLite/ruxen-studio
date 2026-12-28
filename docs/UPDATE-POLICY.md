# Following Roblox and upstream updates

Ruxen tracks public changes, not proprietary implementations. We intend to review the official [Roblox Creator Hub release notes](https://create.roblox.com/docs/release-notes), [engine API reference](https://create.roblox.com/docs/reference/engine), [Open Cloud documentation](https://create.roblox.com/docs/cloud) and [rustudio upstream](https://github.com/rustudio-org/rustudio/releases).

For every relevant change:

1. Record the upstream version/reference, documented behavior, current Ruxen behavior and affected feature. Check whether it is public, beta or unavailable to this editor.
2. Prioritize security, format compatibility, creator workflows and regression fixes. Keep speculative or unsupported items visible in the compatibility register.
3. Build a minimal independent reproduction using public specifications, permitted observations and rights-cleared synthetic fixtures. Implement independently in Rust wherever practical; do not copy private Roblox code, bypass service controls or redistribute proprietary assets.
4. Verify before/after correctness, permission boundaries and relevant performance. A new API name or successful compile alone does not count as feature support.
5. Review the change through a scoped pull request. Update the changelog and compatibility register; test distribution builds separately. Never silently enable a new account scope or publish action.

Upstream security fixes and compatible changes may be adopted with license and attribution preserved, but never blindly merge changes that restore disabled legacy account/relay behavior.

Initial Creator Hub tracking baseline: version 751; the separately pinned public engine dump used by the source audit is 0.750.0.7502041. They are distinct observations, not evidence that Ruxen supports all features in either. Initial items to review include the default simulation/animation binding frequency, rotated spawn camera behavior, Script Stats for ModuleScripts and the documented animation-buffer import API.
