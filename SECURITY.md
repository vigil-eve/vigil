# Security policy

## Supported versions

Only the latest release gets fixes. Vigil updates itself automatically, so you normally have it.
Until the first release, only the `main` branch counts.

## How to report

**Please report privately**, never in Discord or another public place:

1. On Vigil's GitHub page, open the **Security and quality** tab and click **Report a
   vulnerability**.
2. If that doesn't work, write to **FlailleEVE@gmail.com**.

## What to include

- the Vigil version (Settings › About);
- what happens, and the steps to reproduce it;
- what an attacker could do with it.

Never send real EVE logs or personal data. Invented examples are enough.

## In scope

- The updater and the release files (signatures, `latest.json`).
- Share links and the share page (`web/share`).
- The External Mapper window and its isolation from the rest of Vigil (CLAUDE.md, rule 11).
- EVE sign-in and its stored tokens.
- Clipboard and log reading: anything that could leak data that isn't EVE data, or send data off
  the PC.
- Network calls (ESI, zKillboard, EVE-Scout) and the Online features switch. What is sent where is in
  [PRIVACY.md](PRIVACY.md); a call that isn't listed there, or that happens while the switch is off, is
  a security problem.

## Out of scope

- EVE Online itself, ESI, zKillboard, EVE-Scout, Discord, and the mapper sites users open. Please
  report those to their owners.
- Game balance and in-game exploits.
- Anything that needs the attacker to already control the user's PC.

## What happens next

Vigil is maintained by one person in spare time. Reports get a reply on a best-effort basis, usually
within a week. A fix ships as a normal automatic update, and you are credited in the release notes if
you want to be.

There is no bug bounty.

## Other bugs and ideas

Anything that isn't a security problem goes to [Discord](https://discord.gg/Duzc7TpXwZ) or
FlailleEVE@gmail.com.
