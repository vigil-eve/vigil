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

- [x] **Private vulnerability reporting**: Enable. `SECURITY.md` sends people to its button. Done
      (owner, 2026-12-18).
- [x] **CodeQL analysis**: Set up, then Default. Check that the languages are Rust,
      JavaScript/TypeScript and GitHub Actions, then Enable CodeQL. Done (owner, 2026-12-18).
- [x] **Secret Protection** (secret scanning): Enable, if it isn't on already. Done (owner, 2026-12-18).
- [x] **Push protection**, under Secret Protection: Enable. Done (owner, 2026-12-18).
- [x] Signed out or from another account, check that the "Security and quality" tab shows **Report a
      vulnerability**. Done (owner, 2026-12-18).

## The owner's steps, in order

Everything done by hand, from now to the first signed release. Steps 1 to 5 are done (2026-12-18).

**What happened instead of a purge (2026-12-18):** the force-push of the clean commit was done on
2026-12-17. Rather than wait for GitHub Support to purge the old commits, the owner deleted the old
repo and recreated `vigil-eve/vigil` as public, then `main` (4 commits, starting with the clean one)
was pushed to it. The old commits are not on GitHub any more (checked: they return Not Found). The
Support ticket is closed.

**Backups, outside the repo and never pushed:** the full old history is in
`C:\dev\vigil-history-backup.bundle`, and the clean repo as pushed to the new repo is in
`C:\dev\vigil-clean-backup.bundle`.

### 1. Before the force-push

- [x] The updater key made, kept offline, and the two secrets created (`TAURI_SIGNING_PRIVATE_KEY`,
      `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Both re-added to the new repo (owner, 2026-12-18).
- [x] The Part 0 scan of the files is clean (done 2026-12-16), and the history scan of Part 1 is
      reviewed (2026-12-18). The old history is gone with the old repo, so no purge is needed.

### 2. The force-push

- [x] Claude Code replaced `main` with the one clean commit, after the owner's yes (2026-12-17). The
      repo was then recreated and `main` pushed to it (2026-12-18).

### 3. Right after it, still private

- [x] Delete any other branches and tags on GitHub (2026-12-18: the new repo has `main` only, no tags).
- [x] Delete old workflow runs and their artifacts from the private period (2026-12-18: gone with the
      old repo).
- [x] Check that GitHub shows only the clean history (2026-12-18: 4 commits).

### 4. Flip to public

- [x] The new repo was created public (2026-12-18).

### 5. Right after going public

- [x] **Issues and pull requests:** Settings › General › Features: untick Issues and Wiki, and set
      Pull requests to **Collaborators only** (GitHub now lets pull requests be restricted). Issues off
      (owner, 2026-12-18); Pull requests: Collaborators only, Wiki off (owner, 2026-12-19). The Data
      check workflow and Dependabot can still open their pull requests.
- [x] **Actions permissions** (Settings › Actions › General): Workflow permissions **Read repository
      contents**; Actions permissions **Allow vigil-eve, and select non-vigil-eve, actions** with
      "Allow actions created by GitHub" ticked and these listed: `tauri-apps/tauri-action@*`. Done
      (owner, 2026-12-18).
- [x] **Branch protection on main** (Settings › Rules › Rulesets › New branch ruleset, target the
      default branch): Restrict deletions and Block force pushes. Done (owner, 2026-12-18): force pushes
      to `main` are now blocked.
- [x] Private vulnerability reporting, CodeQL default setup, Secret Protection and push protection: the
      list in "BEFORE PUBLIC: as soon as the repo is public" above. Done (owner, 2026-12-18).
- [x] **GitHub Pages:** Settings › Pages › Source: **GitHub Actions**. Then Actions › Web pages › **Run
      workflow**, and open a real share link. Done (owner, 2026-12-18).
- [x] **MFA** on the owner's GitHub account (SignPath requires it). Done (owner, 2026-12-18).

### 6. First release

- [x] Push the tag: `git tag v0.1.0` then `git push origin v0.1.0` (the version in
      `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json` must match). Done
      2026-12-18 (on a5e6084).
- [x] Wait for the **Release** workflow, then check the draft: the installer, its `.sig`,
      `latest.json`, `SHA256SUMS.txt`, and the attestations (Actions › the run › Attestations, or
      `gh attestation verify` on the downloaded installer). Done 2026-12-18: all passed, and the
      signature checks against the public key.
- [x] Write "What's new" in the notes, then **Publish release**. Published by the owner 2026-12-19;
      the public files match the checked draft, and the updater address returns 0.1.0.
- [x] Install 0.1.0 from the release page. Done 2026-12-19 by the owner, on a separate Windows account:
      it works.
- [x] Check it against the real updater address: Online features on, then a 0.1.1 release later should
      download and install at the next start. Done 2026-12-19: 0.1.1 published, the owner's 0.1.0
      install updated itself and showed "Updated to 0.1.1".
- [x] Upload the installer to VirusTotal and add the report link to the release notes (2026-12-18):
      https://www.virustotal.com/gui/file/5b33cf5265203adc5805ac43063b07552fb8c3a16d43cba01cb8818624f40439
      (1/69: only Trapmine's low-confidence machine-learning guess "Suspicious.low.ml.score").
      Microsoft's final determination on the installer: **Not malware** (submission 2026-12-18). Both
      are in the 0.1.0 release notes.
- [x] **VirusTotal is automatic** from 0.1.5 (owner, 2026-12-20): the Release workflow's `virustotal`
      job (`tools/virustotal.py`) checks the draft's installer against `SHA256SUMS.txt`, uploads it
      unless VirusTotal already knows it, waits for the analysis, and puts the result in the job
      summary and in the draft's notes (the VirusTotal line of "Check your download" only). It never
      blocks or publishes. The key is the `VT_API_KEY` secret (free public API), set by the owner with
      `gh secret set VT_API_KEY --repo vigil-eve/vigil`; without it the job is skipped with a notice.
      A dry run on a file in the repo: Actions › Release › Run workflow.

**Every release, before Publish:** open the Release run's **Summary** and read the VirusTotal part:
the count, Microsoft's verdict and every engine that flags the file.
- ⚠ **warning** (Microsoft flags it, more than 3 engines flag it, or an engine names a threat rather
  than a machine-learning or heuristic guess): submit the installer to Microsoft
  (microsoft.com/wdsi/filesubmission, Software developer) before publishing, and remove the ⚠ line
  from the notes.
- **The job failed** (no result: refused key, network, timeout) **or was skipped:** upload the
  installer to VirusTotal by hand, as before, and put the link in the notes' VirusTotal line.
- **`Vigil-setup.exe`** (from 0.1.5) is in the draft, and its SHA-256 equals the versioned
  installer's (both lines of `SHA256SUMS.txt`). It is the website's direct download; the updater and
  `latest.json` keep using the versioned file and its `.sig`.

**Every release, after Publish:** download these from the public addresses and check each against
the draft's `SHA256SUMS.txt` (or byte for byte against the checked draft):
- `releases/latest/download/latest.json`: the new version, pointing to the versioned installer;
- `releases/download/vX.Y.Z/Vigil_X.Y.Z_x64-setup.exe`, the versioned installer;
- `releases/latest/download/Vigil-setup.exe`, the website's direct download (from 0.1.5).

- **Note for later releases:** VirusTotal's Sigma rule "BloodHound Collection Files" matches because
  `data/wormholes/wh_groups.json` ends in `_groups.json`. It is cosmetic; consider renaming the file
  in a later version.

## Data updates

The **Data check** workflow (`.github/workflows/data-check.yml`) runs every Monday at 09:00 UTC, and
by hand from Actions › Data check › Run workflow. It rebuilds `data/rykki/rykki_sites.json` (Rykki's
Guide) and `data/sites/eveuni_sites.json` (EVE University wiki via expo-catalog) with their own tools
(`tools/data_check.py`). No change: a green run and nothing else. Rykki's ISK figures alone (the sheet
refreshes its gas and ore prices by itself) are not a change (owner, 2026-12-19). A change: one pull
request from the branch `data-update`, updated in place by later runs until it is merged or closed.

- [x] **Once:** Settings › Actions › General › Workflow permissions: tick **Allow GitHub Actions to
      create and approve pull requests** (the workflow can't open its pull request without it). It is
      greyed out until the same box is ticked in the vigil-eve organization's settings (Settings ›
      Actions › General). Done (owner, 2026-12-19).

When a pull request comes:
1. **Review it:** the summary per source (sites added, removed, changed, with the fields), and the
   diff. New gas and ore prices come along with a Rykki change and are counted in one line.
2. **Merge it** after the tests pass on a PC (`cargo test --workspace`; the Rykki check runs in the
   workflow).
3. **Release a patch version:** raise the version (0.1.0 → 0.1.1) in `src-tauri/tauri.conf.json`,
   `src-tauri/Cargo.toml` and `package.json`, then step 6 above with the new tag. Installed copies get it
   through the updater.

### 7. Then

- [ ] Apply to SignPath Foundation (see `CODE_SIGNING.md`).
