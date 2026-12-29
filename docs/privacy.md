# Privacy rules

These rules bind the code. A change that breaks one of them is a bug, however useful it is.

1. **No query log.** The text of a search is never written to disk, to a log or to a metric.
2. **No cookies and no browser storage.** Settings live in the address, where you can see them.
3. **No identifiers.** We do not make, read or store an ID for a person or a browser.
4. **IP addresses stay in memory.** They are only used to limit abuse, as a keyed hash. The key is
   random, never stored, and is replaced every hour, together with everything counted under it.
5. **No third parties.** Pages load nothing from another server: no fonts, no scripts, no images.
   The icons of sites and the pictures of articles were collected before, and are a part of the page.
   Neither the sites nor Wikipedia learn of your search.
6. **Sites do not learn your search.** Pages send no referrer when you open a result.
7. **Suggestions come from the web pages in the index**, never from what other people searched.
8. **The same results for everybody.** Language and safe search are chosen by you, not guessed.

## What a search still reveals

- The server has to read your search to answer it, and your network connection shows it your IP address.
- Searches are in the address of the results page, so they are in your browser history. Use a
  private window, or turn on "Keep searches out of the address" in the settings, if you do not want that.
- Someone who runs a changed copy of this software can break these rules. The code shows what the
  software does, not what a certain server runs.
