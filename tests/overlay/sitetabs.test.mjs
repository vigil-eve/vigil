// The External Websites tabs on top of the main tile (src/sitetabs.ts). Run: npm test.
// Invented addresses only.

import assert from "node:assert/strict";
import test from "node:test";

import { cleanLetters, siteHost, siteTabs, tabHtml, tabLetters } from "../../src/sitetabs.ts";

const site = (url, extra = {}) => ({ url, letters: "", colour: "cyan", open: false, ...extra });

test("only https addresses with a host give a tab", () => {
  assert.equal(siteHost("https://maps.example.org/region/Test"), "maps.example.org");
  assert.equal(siteHost("  https://maps.example.org  "), "maps.example.org");
  for (const bad of ["http://maps.example.org", "maps.example.org", "file:///C:/x.html", "javascript:alert(1)", "data:text/html,x", "https://", ""]) {
    assert.equal(siteHost(bad), null, bad);
  }
});

test("letters: three capitals or digits, blank ones from the host", () => {
  assert.equal(cleanLetters("dot"), "DOT");
  assert.equal(cleanLetters("a-b c9"), "ABC");
  assert.equal(tabLetters(site("https://maps.example.org")), "MAP");
  assert.equal(tabLetters(site("https://www.example.org")), "EXA", "without www.");
  assert.equal(tabLetters(site("https://maps.example.org", { letters: "DOT" })), "DOT");
});

test("tabs follow Settings order and close up with no gap", () => {
  const tabs = siteTabs([
    site(""),
    site("https://maps.example.org", { colour: "green", open: true }),
    site("http://bad.example.org"),
    site("https://wiki.example.net", { letters: "W1", colour: "violet" }),
  ]);
  assert.deepEqual(
    tabs.map((t) => [t.index, t.letters, t.host, t.border, t.open]),
    [
      [1, "MAP", "maps.example.org", "#4fd08a", true],
      [3, "W1", "wiki.example.net", "#a88bf0", false],
    ],
  );
  assert.deepEqual(siteTabs(undefined), [], "an older settings file: no tabs");
});

test("a tab is a real button named by its letters and host, lit while open", () => {
  const [t] = siteTabs([site("https://maps.example.org", { open: true })]);
  const html = tabHtml(t);
  assert.match(html, /^<button type="button" class="site-tab lit" data-site="0"/);
  assert.match(html, /aria-label="MAP · maps\.example\.org"/);
  assert.match(html, /title="MAP · maps\.example\.org"/);
  assert.match(html, /--tab:#3fc6d8;--tab-fill:#0e3b44/);
});
