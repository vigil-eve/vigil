# Going public: GitHub security settings

The owner changes these by hand on github.com/vigil-eve/vigil, under **Settings**, then **Advanced
Security** (in the sidebar's "Security and quality" section). Names checked against GitHub's docs on
2026-12-16.

## Now (private repo)

- [x] **Dependabot alerts**: Enable. Done (owner, 2026-12-16).
- [x] **Dependabot security updates**: Enable. Done (owner, 2026-12-16).
- [ ] Leave **Dependabot version updates** off. `.github/dependabot.yml` keeps them off with a limit
      of 0.

## BEFORE PUBLIC: licence and privacy (for SignPath Foundation)

- [x] **Voice clips** are AGPL-3.0 and in `data/voice` (owner, 2026-12-16).
- [x] **Online features switch**, `PRIVACY.md`, and a privacy page in the installer (2026-12-16).
- [x] **`CODE_SIGNING.md`** (2026-12-17): its Privacy section links `PRIVACY.md`, and the voice clips
      are Vigil's own (AGPL-3.0), not third-party files.
- [x] **The updater** checks and downloads through the Online features gate (2026-12-16): with the
      switch off, no check and no download.
- [x] **The updater key** (2026-12-17): made by the owner and kept offline; the two GitHub secrets
      exist; its public half is in `tauri.conf.json` (`plugins.updater.pubkey`).
- [ ] **The installer:** look at its privacy page in the first real build.
- [x] **`THIRD_PARTY_LICENSES.html`** (2026-12-17): every shipped crate and npm package with its licence,
      built by `tools/build_licences.py`, opened from Settings › About. The release stops on a licence
      that can't ship with AGPL-3.0.

## BEFORE PUBLIC: scanning the history

- Rykki's Guide data is **meant to be public**: `data/rykki/` and `tools/rykki/` are not findings.
- Still findings: the raw extraction (`parts/`, `P1.json` to `P8.json`) and anything else copied from
  the owner's own folder.

## BEFORE PUBLIC: as soon as the repo is public

- [ ] **Private vulnerability reporting**: Enable. `SECURITY.md` sends people to its button.
- [ ] **CodeQL analysis**: Set up, then Default. Check that the languages are Rust,
      JavaScript/TypeScript and GitHub Actions, then Enable CodeQL.
- [ ] **Secret Protection** (secret scanning): Enable, if it isn't on already.
- [ ] **Push protection**, under Secret Protection: Enable.
- [ ] Signed out or from another account, check that the "Security and quality" tab shows **Report a
      vulnerability**.

## The owner's steps, in order

Everything done by hand, from now to the first signed release. Part 1 (the clean history) is the
force-push in step 2.

### 1. Before the force-push

- [x] The updater key made, kept offline, and the two secrets created (`TAURI_SIGNING_PRIVATE_KEY`,
      `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`).
- [ ] The Part 0 scan of the files is clean (done 2026-12-16), and the history scan of Part 1 is
      reviewed. If it finds anything sensitive in the old history, ask GitHub Support to purge the old
      commits (a force-push leaves them reachable by their hash for a while).

### 2. The force-push

- [ ] Claude Code replaces `main` with the one clean commit, after the owner's yes. The full old history
      stays in a bundle file outside the repo, never pushed.

### 3. Right after it, still private

- [ ] Delete any other branches and tags on GitHub.
- [ ] Delete old workflow runs and their artifacts from the private period (Actions tab, each run's
      **…** menu, **Delete workflow run**).
- [ ] Check that GitHub shows only the clean commit (the commit count on the repo's main page).

### 4. Flip to public

- [ ] Settings › General › Danger Zone › **Change repository visibility** › Public.

### 5. Right after going public

- [ ] **Issues and pull requests:** Settings › General › Features: untick Issues. Pull requests can't be
      turned off: Settings › Moderation options › Interaction limits, or close them as they come.
- [ ] **Actions permissions** (Settings › Actions › General): Workflow permissions **Read repository
      contents**; Actions permissions **Allow vigil-eve, and select non-vigil-eve, actions** with
      "Allow actions created by GitHub" ticked and these listed: `tauri-apps/tauri-action@*`.
- [ ] **Branch protection on main** (Settings › Rules › Rulesets › New branch ruleset, target the
      default branch): Restrict deletions and Block force pushes. This comes AFTER the force-push, or it
      would block it.
- [ ] Private vulnerability reporting, CodeQL default setup, Secret Protection and push protection: the
      list in "BEFORE PUBLIC: as soon as the repo is public" above.
- [ ] **GitHub Pages:** Settings › Pages › Source: **GitHub Actions**. Then Actions › Web pages › **Run
      workflow**, and open a real share link.
- [ ] **MFA** on the owner's GitHub account (SignPath requires it).

### 6. First release

- [ ] Push the tag: `git tag v0.1.0` then `git push origin v0.1.0` (the version in
      `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json` must match).
- [ ] Wait for the **Release** workflow, then check the draft: the installer, its `.sig`,
      `latest.json`, `SHA256SUMS.txt`, and the attestations (Actions › the run › Attestations, or
      `gh attestation verify` on the downloaded installer).
- [ ] Write "What's new" in the notes, then **Publish release**.
- [ ] Install 0.1.0 and check it against the real updater address: Online features on, then a 0.1.1
      release later should download and install at the next start.
- [ ] Upload the installer to VirusTotal and add the report link to the release notes.

### 7. Then

- [ ] Apply to SignPath Foundation (see `CODE_SIGNING.md`).
