Vigil {version} for Windows (English EVE clients only).

**Download:** `Vigil_{version}_x64-setup.exe` below. It installs for your Windows user only, with no
admin rights. Vigil then updates itself, signed, while Online features is on. Download Vigil only from
this Releases page.

**Check your download** (optional):
- SHA-256: in PowerShell, `Get-FileHash .\Vigil_{version}_x64-setup.exe` must match the line in
  `SHA256SUMS.txt`.
- `Vigil-setup.exe` is the same file as `Vigil_{version}_x64-setup.exe` (same SHA-256), with a name
  that doesn't change, for the website's direct download link.
- Build attestation, with the GitHub CLI:
  `gh attestation verify .\Vigil_{version}_x64-setup.exe --repo {repo}`
- VirusTotal: (Owner: the Release workflow puts the report here. If it didn't, upload the installer
  by hand and put the link here.)

Until code signing starts, Windows SmartScreen may warn about an unknown publisher.

[Code signing policy](https://github.com/{repo}/blob/main/CODE_SIGNING.md) ·
[Privacy](https://github.com/{repo}/blob/main/PRIVACY.md) ·
[Security](https://github.com/{repo}/blob/main/SECURITY.md)

## What's new

- (Owner: write the changes here before publishing.)
