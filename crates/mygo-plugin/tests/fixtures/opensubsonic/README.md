# Pinned OpenSubsonic integration fixture

Canonical source: [popomore/mygo-music-opensubsonic](https://github.com/popomore/mygo-music-opensubsonic).
Install that repository in MusicX. This directory is an offline test snapshot,
not the source for plugin development.

`UPSTREAM.json` records the exact upstream commit and SHA256 payload hashes.
`tests/opensubsonic.rs` verifies those hashes before installing this package and
exercising the real QuickJS runtime, adapter, artwork fetcher and audio proxy.

To update the snapshot, test an upstream commit, copy its `plugin.json`,
`index.js`, `locales/en.json`, `locales/zh-CN.json` and `LICENSE` unchanged, then
update the commit and hashes in `UPSTREAM.json`. Run the upstream `npm test` and
MusicX's `cargo test --locked -p musicx-mygo-plugin --test opensubsonic`.
