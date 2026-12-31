# How results are put in order

The same rules hold for every site. There is no list of good or bad sites, and nobody can pay for a
place. The only sites that are named are public ones: the government sites of a few countries, and the offices
that issue a document, such as `uidai.gov.in` for Aadhaar. Both lists are in
[meaning.rs](../crates/index/src/meaning.rs). The numbers here are the ones in the code: if they differ, that is a bug.

## 1. Which pages fit

A page has to have every word of the search, somewhere. Small words such as "the" and "how" help
but are not needed. If fewer than 300 pages have all words of a longer search, or if it is about a public service, pages that miss up to
a third of them may come in between, with a lower score. The name of a country is never left out.

Where a word stands decides how much it counts (BM25, times these factors):

| Place | Factor |
|---|---|
| Title | 2.25 |
| Texts of links from other sites | 2.5 |
| Address | 1.6 |
| Headings | 1.4 |
| Description and text | 1 |

Words that stand next to each other in the search count extra if they do so on the page.

## 2. The standing of a page

This is known before anybody searches: `(1 + 0.6 a + 0.5 v + 0.25 i + 0.5 m) × q`

| | What | How |
|---|---|---|
| a | Trust in the site | PageRank between sites. A thousand links from one site count once |
| v | Votes for this page | How many other sites link to it, on a logarithmic scale up to 100. Sites with one name in several countries, such as `example.it` and `example.fr`, have one vote together and none for each other |
| i | Importance inside its site | How many pages of its own site link to it, on the same kind of scale up to 200 |
| m | Known in an encyclopedia | Only for articles from the files that Wikipedia publishes: how many other articles link to it, on the same kind of scale up to 100,000 |
| q | Signs of a poor page | See below |

| Sign | Factor |
|---|---|
| Fewer than 40 words | 0.6 |
| Mostly links | 0.8 |
| 2 or 3 ad and tracking scripts | 0.93 |
| 4 or more ad and tracking scripts | 0.85 |
| Three words make up 30% of the text | 0.4 |
| Repeats itself in its title | 0.6 |
| No title | 0.6 |

The first choice of pages uses the standing to the power of 0.75, so that a well known site does not
win over a page that fits better.

Link farms are not in the index at all, and their links do not count. A page belongs to one if it has no
link to another page of its own site, links to 15 or more other sites, and most of those that we know
have the same shape. Language and topic play no part. See [farms.rs](../crates/index/src/farms.rs).

## 3. A closer look at the best 300

| What | Factor |
|---|---|
| The title is exactly the search | 1.6 |
| All words are in the title | 1.2 |
| Two or more other sites call the page by these words | 1.3 to 1.8 |
| An article that has this as another name, such as "UK" | 1.1 |
| The official site of the thing with this name, as its Wikipedia article says | 2.2 |
| The front page of the site with this name | 1.8 to 4.5 |
| Another page of that site | up to 1.2 |
| "Who is" with a name that only one person uses on their own site, and this is its front page | 6 |
| The search is the name of a site with "login", "sign in", "net banking" or "website" after it, and this is the front page of that site | 1.5, times the factors for the name alone |
| The share of the search that is in the title and the address, where rare words count more | 1 to 1.5 |
| Misses a word of the search | 0.6 |
| The search asks how to do something, and the page says "how to" | 1.25 |
| The search asks how to do something, and the page is an encyclopedia article | 0.6 |
| The search is about a public service, such as a passport, and a government's site has a page about it in its title or address | 2 |
| The search names a document, and the page is on the site of the office that issues it. This replaces the factor above | 2 |
| That page has little text, but other sites link to it | the loss for little text is taken back |
| The same, but the search names a country and the office is one of another country | 0.25 |
| The same, but neither the site nor the title is about that country | 0.6 |
| A translation, such as `/de/` or `de.example.org`, if the site also has an English page that fits. Not if the search has letters other than A to Z | 0.4 |

"Who is", "what is" and "tell me about" before a name are also looked up without these words, and the better score counts.

The front page of a site is the one at `/`. If we do not have that, a page such as `/in/en/` or `/home` in English takes
its place. The name of a site is the last part of its address before the ending: `github` for `github.com`. For
`axis.bank.in` it is `axis` and `axis bank`, because only banks can have such an address. If a Wikipedia article names
no official site, but has an address such as `Hotstar.com` among its other names, that is taken as the official one.

The official address of a few services only leads to a form for logging in, or shows an error: Gmail, Google Drive
and the State Bank of India. `service_page` in `meaning.rs` names the page to show for each. It gets a factor of 5.

If the search names a document that one office issues, up to 300 pages of that office are looked at too, even if
they have only one word of the search. Its front page, and pages with "home" in the title, always count as pages about the document. So far this is for Aadhaar, PAN, voter cards and provident funds of India.
"Voter card" is taken as the Indian one, unless the search names another country. "PF" is taken as the provident
fund if there is no other word that says what it is, so "zanu pf" finds the party.

### The box about a person

If no article has the name, the box can come from the person's own site. The front page has to describe one
[schema.org Person](https://schema.org/Person) as JSON-LD, with a `name` and best also `jobTitle`, `description` and
`sameAs` for profiles on other sites. The address has to have the same name, as `annclove.example` for Ann Clove, and the
site has to be among the first three results. "Who is Ann" also finds it, if Ann is an `alternateName` there, no known
article has that name and nobody else in the index does. This works for everybody alike. The box says that the words come from the
person's own site, because nobody has checked them. It does not change the order of the results.

### Sites that refuse the crawler

Some servers answer the crawler with "403 Forbidden", so we have none of their pages. If a Wikipedia article names
such a site as the official one, its front page is in the index under the name and the short description of that
article. If none does, it is there under its address. The usual rules decide its place, but it has no text that could fit or fail.
The result says that we could not read the site. We never try to get around a refusal, and a site whose robots.txt
keeps the crawler out is not listed at all.

## 4. Variety

Every further page of the same site counts for 0.75 of the one before, so one site cannot fill the
page. Pages with nearly the same text are shown once.

## The box about a name

If one of the first five results is a Wikipedia article with exactly this name, and at least 20 other
articles link to it, its first paragraph is shown in a box, with its source. The words are those of the
article. Nothing is written or changed by a machine.

## Checking it

- **Why this result** under each result lists the factors that were used.
- `clove-search find --why your words` does the same on the command line.
- All weights are in [weights.rs](../crates/index/src/weights.rs). `clove-search measure --set title=3`
  tries another value, and `--sweep` tries several for each weight.
- [quality/fresh.txt](../quality/fresh.txt) is a second list. Weights are never tuned with it. It shows
  whether a change helps in general or only on the first list. [quality/india.txt](../quality/india.txt) and
  [quality/india-fresh.txt](../quality/india-fresh.txt) do the same for everyday searches in India.
- `clove-search measure` runs the searches in [quality/searches.txt](../quality/searches.txt) and says
  how often a good page came first. Run it before and after every change to the ranking.

## What does not count

Who you are, where you are, what you searched for before, what other people click on, and whether a
site shows ads of a certain company.

## Forms of words and countries

In titles, headings, addresses and link texts, other forms of a word count too, at 0.7 of the word itself:
`grow` finds "growing", `renewal` finds "renew", and `tyre` finds "tire". The name of a country also
matches the sites of that country, so `passport india` finds `passportindia.gov.in`. The rules and the word
lists are in `crates/index/src/meaning.rs`.
