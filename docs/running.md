# Running it yourself

You need [Rust](https://rustup.rs) and a few gigabytes of disk.

```
cargo build --release
target/release/clove-search crawl --seeds seeds/general.txt --pages 20000
target/release/clove-search index
target/release/clove-search serve
```

Then open http://localhost:7700.

## Before a large crawl

- Set `CRAWLER_NAME` to a name of your own and `CRAWLER_CONTACT` to a page that says who you are and
  how to reach you. Site owners need this, and some sites refuse crawlers without it.
- Do not lower the rest between visits. One and a half seconds is the default, and one is the least.
- Check what the crawler sees on a page with `clove-search visit https://example.org/`.

A crawl can be stopped with Ctrl+C at any time. The next one goes on from there.

## Keeping the index fresh

```
clove-search crawl --refresh-days 30 --pages 50000
clove-search index
```

Pages from several crawls can go into one index: `clove-search index --crawl data/crawl --crawl data/other`.

A server that is running notices the new index by itself and switches to it.

## Web archives

`clove-search import file.warc.gz` takes the pages of a web archive, for example from
[Common Crawl](https://commoncrawl.org/get-started). Read their terms first.

## On a server

```
docker build -t clove-search .
docker run -v clove-data:/data -p 127.0.0.1:7700:7700 clove-search
```

Put a web server with HTTPS in front of it, and set:

| Setting | Value |
|---|---|
| `PUBLIC_ADDRESS` | The address that people use, such as `https://search.example.org` |
| `BEHIND_PROXY` | `true`, if the web server in front writes `X-Forwarded-For` |

**Turn off the access log of that web server.** It would hold every search with an IP address, and
break the [privacy rules](privacy.md). With nginx: `access_log off;` and `error_log /dev/null crit;`.
