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

## Wikipedia

`clove-search wikipedia` takes the 300,000 best known articles from the files that Wikipedia publishes
for reuse, so its servers do not have to be crawled. The English file is 27 GB. It is read as it comes
and never kept, but the first pass needs about 6 GB of disk until the choice is made. A connection that
breaks is taken up again.

```
clove-search wikipedia --lang en
clove-search index --crawl data/crawl --crawl data/wikipedia
```

`--lang simple` is a good start: it is seventy times smaller. The texts are under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), so the source has to stay with them.

Its articles also name the official sites of what they are about. That is a good and neutral list of
sites to begin with. A few pages of each are enough to find them by their name:

```
clove-search crawl --folder data/sites --sites-of data/wikipedia --pages-per-host 3 --pages 100000
```

`seeds/everyday.txt` has sites about food, health, homes, shopping, travel and sport, and
`seeds/howto.txt` has instructions and Indian public services. `seeds/india.txt` has the banks, shops, travel sites
and other services that people in India use every day. Give those more pages of each host, and add
`--only-seeds` to stay on them. With `--known data/other`, pages of another crawl are not visited again.

A front page that the server refuses (401 or 403) is noted with its address only. See
[ranking.md](ranking.md) for what the index does with it.

## Icons of sites

`clove-search icons` asks the sites of a crawl for their icons, and puts them into the index. It obeys
robots.txt, and each site is asked once. An icon takes about 1 KB. Without them, results have letters.

## Pictures of articles

`clove-search photos` gets a small picture for the 50,000 best known articles of the Wikipedia import, and
puts them into the index. Each takes about 13 KB. Only pictures under a free licence are taken, and the box
shows who made each one. Articles about sex and gore get none.

A person can give you a picture for the box about their own site. It is not taken from the site by itself:

```
clove-search photos --site https://annclove.example/ --file ann.jpg --author "Ann Clove"
```

Set `CRAWLER_CONTACT` to a page or an address where Wikimedia can reach you. It then allows 200 questions a
minute instead of 10, which makes this about an hour instead of more than three. It can be stopped and goes on later.

## Reading a few sites again

A new crawl of a few small sites can go into the current index without building it again, also while the program
answers searches:

```
clove-search crawl --folder data/again --seeds again.txt --only-seeds --pages-per-host 200
clove-search refresh --crawl data/again
```

Start with an empty folder each time, because pages that are not in it are taken out of the index. If a site has less
than half of its pages, or no front page, it is taken as broken and nothing changes. What other sites say about it
stays as it was in the last whole index.

## On a small server

The program loads up to 450 MB of the index into memory when it starts, and before it switches to a newer
one. If the index is larger than the memory, also lower the read-ahead of the disk. Many systems read 2 MB
for every small piece that a search needs, which pushes useful parts out of memory again:
`echo 32 > /sys/block/sda/queue/read_ahead_kb`. With 1 GB of memory and 427,000 pages, a first search took
0.1 to 0.4 seconds instead of about one.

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
