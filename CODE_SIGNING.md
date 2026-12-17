# Code signing policy

Vigil's Windows releases are signed so that Windows can confirm they came, unchanged, from this
repository.

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

> Status: draft. SignPath Foundation signing starts once Vigil is accepted into its open-source
> program. Until then, releases are unsigned; check them with the SHA-256 checksums and the
> GitHub build attestation published with each release.

## What is signed

- Only files built from this repository by the GitHub Actions release workflow
  (`.github/workflows/release.yml`): the Vigil program and its Windows installer.
- Nothing built on a personal computer is ever signed.
- Vigil's own voice clips (`data/voice`) are part of Vigil, under the same AGPL-3.0 licence as
  the code.
- Third-party files bundled with Vigil (open-source libraries and game and site data) are not
  presented as Vigil's own work. Their licences are listed in `THIRD_PARTY_NOTICES.md` and
  `THIRD_PARTY_LICENSES.html`.

## Team roles

Vigil is open source, not open contribution: pull requests are not accepted.

| Role | Who |
|---|---|
| Committers and reviewers | [Flaille](https://github.com/vigil-eve) (project owner) |
| Approvers (every release signing request) | [Flaille](https://github.com/vigil-eve) |

All team members use multi-factor authentication on GitHub and on SignPath.

## Release process

1. A release is tagged on `main` (`vX.Y.Z`).
2. GitHub Actions builds the program and installer from that tag.
3. The build is submitted to SignPath; the approver checks the version and the changelog, then
   approves the signing request.
4. The signed files, their SHA-256 checksums and the build attestation are published on the
   GitHub Releases page.

**Vigil is only distributed from this repository's Releases page.** Copies from anywhere else
are not official.

## Privacy

Vigil's full privacy policy is in [PRIVACY.md](PRIVACY.md). In short:

- Vigil runs on your PC and keeps its data there. It never reads EVE's memory, cache or network
  traffic, and never sends input to the game.
- Vigil collects nothing for its author: no analytics, no telemetry, no crash reports, no
  account.
- The online features (EVE's ESI and sign-in renewal, zKillboard, EVE-Scout and the update check
  on GitHub) can be turned off in Settings › About › Online features. Off, Vigil sends nothing by
  itself.
- EVE sign-in, the External Mapper and links you open happen only when you start them.

PRIVACY.md lists exactly what is sent to each service, and when.
