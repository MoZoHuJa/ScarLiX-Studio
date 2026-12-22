# Example Plugin (sample manifest)

Universal SUDP plugin manifest from guide section 10.2. This sample
ships a manifest and this README only — there is intentionally no
`src/main.luau`, and ScarLiX Studio never executes plugin code when a
project is opened, validated or exported (guide section 10.4).

The Noctalia adapter can translate this manifest plus a widget
descriptor into a verified Noctalia plugin scaffold (`plugin.toml` +
Luau entry + translations) as inert text for review. Installing or
enabling it in Noctalia is always a separate, explicit user action.
