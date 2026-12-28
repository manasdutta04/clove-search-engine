# Clove Search

**A private, neutral web search engine with its own index. No AI, no account, no tracking.**

Clove Search crawls the web, builds its own index and ranks pages with rules that anyone can read.
It works in any browser that lets you choose a search engine.

> **Early version.** The index is small, so many searches will find little. Keep another search
> engine at hand.

## Principles

1. **No tracking.** No query log, no cookies, no identifiers, no third-party requests. See [privacy](docs/privacy.md).
2. **Neutral.** The same search gives the same results to everybody. No paid places, no hand-made boosts for single sites. See [ranking](docs/ranking.md).
3. **No AI.** Results are pages that people wrote, not generated text.
4. **Open.** The crawler, the index, the ranking and its weights are all in this repository.
5. **Works everywhere.** Every page works without JavaScript.

## Try it

```
cargo build --release
target/release/clove-search crawl --seeds seeds/general.txt --pages 20000
target/release/clove-search index
target/release/clove-search serve
```

Then open http://localhost:7700. More is in [running it yourself](docs/running.md). There is also an
[API](docs/api.md).

## How it fits together

See [architecture](docs/architecture.md).

| Crate | What it does |
|---|---|
| `clove-core` | Addresses, the query language, shortcuts and instant answers |
| `clove-crawl` | A polite crawler that follows robots.txt |
| `clove-index` | The index, the link graph and the ranking |
| `clove-web` | The website, the API and the browser integration |
| `clove-search` | The command line program |

## Helping

See [CONTRIBUTING.md](CONTRIBUTING.md). Bad results are bugs too, so please report them.

## License

[AGPL-3.0](LICENSE) or later. If you run a changed version for others, share your changes. The name
"Clove" and its logo are not covered by the license.
