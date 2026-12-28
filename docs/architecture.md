# Architecture

```
 seeds ──► frontier ──► fetcher ──► extractor ──► page store
              ▲        (robots,        │           (segments)
              └──────── politeness) ◄──┘ links        │
                                                      ▼
 browser ◄── web server ◄── searcher ◄── index ◄── index builder
                                                  (link graph, spam, duplicates)
```

**Crawling and searching are separate.** The crawler writes plain page segments. The index is built
from them and can always be thrown away and built again, so a new ranking idea never needs a new crawl.

**The index is never changed while it is served.** A build writes a new folder and then switches to it.

**One machine first.** One program does everything. The page store is split into segments, so the
work can be spread over machines later without a new format.

| Choice | Why |
|---|---|
| Rust | Fast enough for a crawl of millions of pages on one machine, and safe with hostile input |
| [Tantivy](https://github.com/quickwit-oss/tantivy) | A proven search library under the MIT license |
| Pages made on the server | Works without JavaScript, and there is less code to trust |
| Gzipped JSON lines for pages | Can be read by any tool |
