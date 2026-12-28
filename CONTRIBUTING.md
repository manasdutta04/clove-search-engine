# Contributing

Thank you for helping. Small changes are welcome as they are. Please open an issue first for large ones.

1. `cargo fmt`, `cargo clippy --workspace --all-targets` and `cargo test --workspace` must pass.
2. One change in each commit, with a message that says what is different now.
3. A change to the ranking needs the result of `clove-search measure` before and after, and an update of
   [docs/ranking.md](docs/ranking.md).
4. Rules are the same for all sites. We do not accept changes that name a site to help or hurt it.
5. Nothing may break the [privacy rules](docs/privacy.md).

Bad results are bugs too. Open an issue with the search, what you got and what you hoped for. Leave out
searches that say something about you.

Your work is published under [AGPL-3.0](LICENSE) or later.
