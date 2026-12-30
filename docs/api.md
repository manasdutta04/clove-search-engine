# API

`GET /api/search?q=clove` answers with JSON. No key is needed. The limits are the same as for the site:
30 searches at once and 60 in a minute.

| Name | Meaning |
|---|---|
| `q` | The search, with the same filters as on the site |
| `p` | The page of the results, from 1 to 30 |
| `lang` | `en` for pages in English only. For another language, write `lang:de` in the search |
| `safe` | `off` to include adult pages |
| `time` | `week`, `month` or `year` |

`GET /suggest?q=clo` answers in the form that browsers expect: `["clo",["clove","cloud"]]`.
