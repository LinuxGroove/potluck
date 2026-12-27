# Market page audit (from the Luanti review)

Luanti's ContentDB gives every package a licence, reviews, what it depends on and what uses it, screenshots and a version list. This compares that with Potluck's public creation page (`tools/sitelib/market.py`, `creation_page`) and the public API (`/api/public/creations`). Checked against `main` on 2026-12-27, from the code only. The market's own web pages were not looked at.

| ContentDB shows | The website's page today | Gap |
|---|---|---|
| Licence | Shown in the facts list, and in the page's JSON-LD. Falls back to "see its page" when blank | None. Uploads should require one (check the market's checks) |
| Reviews or ratings | Stars only. The game has Favorite (`Act::Favorite`) and thumbs in Discover, but the public API doesn't send them | Add thumbs percent to the public creation JSON, then show it |
| What it depends on | Not shown. A creation's `[uses]` is known to the market | List `uses` with links to their pages |
| What uses it | Not shown. The market already counts this for boards (`includes`), and Discover has `used_by` | Add a `used_by` count to the public creation JSON, then show "In N worlds and games" |
| Screenshots | One cover picture | Fine for now. More pictures wait for the game taking more |
| Version list and changes | Only the newest version number | Low value until makers write change notes |
| Games, mods and packs on separate shelves | One shelf per kind, with Worlds and Mini games apart | None |

## Follow-ups

1. **`used_by` count and `uses` list in `/api/public/creations`.** Additive, so older snapshots keep working. It changes `docs/market-api.md` here and `public.rs` in `potluck-market`; the contract and this repository go first, the market second, and the market deploy needs Ken's go-ahead.
2. **Thumbs percent** in the same response, if Discover's number is safe to show publicly (it counts only votes from players whose play was measured on our servers).
3. Show both on the website's creation page, hidden when zero.

Nothing here changes the all-ages filter.
