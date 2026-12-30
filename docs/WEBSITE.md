# The Vigil website

The home page lives at https://vigil-eve.github.io/vigil/. It is one static file, `web/index.html`,
with its pictures in `web/assets/`. The setup guide is at https://vigil-eve.github.io/vigil/guide/:
`web/guide/index.html`, with its pictures in `web/guide/img/` (made by `npm run demo:guide`, see
`docs/GUIDE.md`). The home page's GUIDE link goes there.

## How it is deployed

The **Web pages** workflow (`.github/workflows/pages.yml`) publishes the whole `web/` folder to
GitHub Pages. It runs on every push to `main` that changes `web/**` (and the share viewer's sources),
or by hand from Actions › Web pages › Run workflow. There is no build step for the home page: what is
in `web/` is what goes live.

The same folder holds the share-link viewer at `web/share/`, served at
https://vigil-eve.github.io/vigil/share/. That address is fixed in every installed copy of Vigil
(CLAUDE.md rule 14) and must not move.

## Known and deliberate

- **No version number on the page.** It would go stale; the Download button always downloads the
  latest installer.
- **Direct download (owner, 2026-12-20; from 0.1.5):** the Download button is
  `https://github.com/vigil-eve/vigil/releases/latest/download/Vigil-setup.exe`, the installer under a
  name that never changes (every release since 0.1.5 has it; `tools/release.py` makes it). The small
  link under the button goes to `releases/latest` for the notes and the checks. The guide's Download
  section uses the same two links.
- **The guide follows a version.** It says which (0.1.10 today). After a UI change, rebuild its
  pictures and check its text (`docs/GUIDE.md`).
- **The hero image** (`assets/vigil-hero.jpg`, 1440 x 810, replaced by the owner 2026-12-20) has the
  page's heading and intro baked in, and its travel window header reads "SING LARSON". Every pilot and
  corporation name in it is invented. A new image keeps the file name; change the `<img>` width, height
  and aspect-ratio in `index.html` to its size, and raise the `?v=` number on `og:image` (see below).

## What to check when the page changes

- **Relative paths only**, so the pages work under `/vigil/`: `assets/…`, `share/favicon.svg`,
  `share/fonts/…` (from the guide: `../share/…`, `img/…`). The full addresses are `og:url` and `og:image`
  (`https://eve-vigil.com/…`), which link previews need. Discord and other sites keep a preview by the
  image's address, so `og:image` ends in `?v=N` (2 since the 2026-12-20 hero): raise it whenever the hero
  image changes, or old previews keep the old picture.
- **No outside requests:** no web fonts from another site, analytics or outside scripts. The fonts are
  the Barlow Semi Condensed files in `web/share/fonts/` (OFL). Links the user clicks (GitHub,
  Discord) are fine.
- **Links:** the Discord invite matches `config/links.json`. Download goes to
  `https://github.com/vigil-eve/vigil/releases/latest/download/Vigil-setup.exe` and downloads the
  installer (its SHA-256 matches the latest release's `SHA256SUMS.txt`); the small link under it goes
  to `https://github.com/vigil-eve/vigil/releases/latest`. The footer reaches CODE_SIGNING.md,
  PRIVACY.md, SECURITY.md, THIRD_PARTY_NOTICES.md and the Releases page.
- **The Fenris Creations notice** in the footer may be shorter than the one in `src/settings.ts` and
  the README, but must not contradict them.
- **No real names** (CLAUDE.md rule 5): pictures may not show real pilot, corporation, alliance or
  channel names.
- **Test locally:** run `python -m http.server` from `web/`. Look at the page at desktop width and
  at about 390 px: the heading shrinks on phones, the tiles GIF plays, the fonts load, and nothing
  overflows sideways. Check that `/share/` and `/guide/` still open.
- **After the push:** the Web pages run is green, the live page shows the change, `/vigil/guide/`
  opens, and a share link still opens under `/vigil/share/`.
