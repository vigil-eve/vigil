# The Vigil website

The home page lives at https://vigil-eve.github.io/vigil/. It is one static file, `web/index.html`,
with its pictures in `web/assets/`.

## How it is deployed

The **Web pages** workflow (`.github/workflows/pages.yml`) publishes the whole `web/` folder to
GitHub Pages. It runs on every push to `main` that changes `web/**` (and the share viewer's sources),
or by hand from Actions › Web pages › Run workflow. There is no build step for the home page: what is
in `web/` is what goes live.

The same folder holds the share-link viewer at `web/share/`, served at
https://vigil-eve.github.io/vigil/share/. That address is fixed in every installed copy of Vigil
(CLAUDE.md rule 14) and must not move.

## Known and deliberate

- **No version number on the page.** It would go stale; the Download button always goes to
  `releases/latest`.
- **No GUIDE link yet.** The user guide will come later at `/vigil/guide/`.
- **The hero image has text baked in** (`assets/vigil-hero.jpg`). The owner will replace it.

## What to check when the page changes

- **Relative paths only**, so the page works under `/vigil/`: `assets/…`, `share/favicon.svg`,
  `share/fonts/…`. The one full address is `og:image`, which link previews need.
- **No outside requests:** no web fonts from another site, analytics or outside scripts. The fonts are
  the Barlow Semi Condensed files in `web/share/fonts/` (OFL). Links the user clicks (GitHub,
  Discord) are fine.
- **Links:** the Discord invite matches `config/links.json`. Download goes to
  `https://github.com/vigil-eve/vigil/releases/latest`. The footer reaches CODE_SIGNING.md,
  PRIVACY.md, SECURITY.md, THIRD_PARTY_NOTICES.md and the Releases page.
- **The Fenris Creations notice** in the footer may be shorter than the one in `src/settings.ts` and
  the README, but must not contradict them.
- **No real names** (CLAUDE.md rule 5): pictures may not show real pilot, corporation, alliance or
  channel names.
- **Test locally:** run `python -m http.server` from `web/`. Look at the page at desktop width and
  at about 390 px: the heading shrinks on phones, the tiles GIF plays, the fonts load, and nothing
  overflows sideways. Check that `/share/` still opens.
- **After the push:** the Web pages run is green, the live page shows the change, and a share link
  still opens under `/vigil/share/`.
