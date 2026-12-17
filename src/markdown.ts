// Shows PRIVACY.md in the settings window. Only what that file uses: headings, paragraphs, lists
// (with one level of sub-items), a table, bold and code. Everything is escaped first.

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const inline = (s: string) => esc(s).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/`(.+?)`/g, "<code>$1</code>");

export function markdownHtml(text: string): string {
  const out: string[] = [];
  for (const block of text.replace(/\r/g, "").trim().split(/\n{2,}/)) {
    const lines = block.split("\n");
    const heading = /^(#+) (.*)/.exec(block);
    if (heading) {
      // The file's own title is the row's name already.
      if (heading[1].length > 1) out.push(`<p class="vh">${inline(heading[2])}</p>`);
    } else if (block.startsWith("|")) {
      const cells = (l: string) => l.split("|").slice(1, -1).map((c) => inline(c.trim()));
      const [head, , ...rows] = lines;
      const tr = (l: string, tag: string) => `<tr>${cells(l).map((c) => `<${tag}>${c}</${tag}>`).join("")}</tr>`;
      out.push(`<table>${tr(head, "th")}${rows.map((r) => tr(r, "td")).join("")}</table>`);
    } else if (block.startsWith("- ")) {
      // A line that starts no item goes on from the one before.
      const items: { sub: boolean; text: string }[] = [];
      for (const l of lines) {
        const item = /^( *)- (.*)/.exec(l);
        if (item) items.push({ sub: item[1].length > 0, text: item[2] });
        else items[items.length - 1].text += ` ${l.trim()}`;
      }
      out.push(`<ul>${items.map((i) => `<li${i.sub ? ' class="sub"' : ""}>${inline(i.text)}</li>`).join("")}</ul>`);
    } else out.push(`<p>${inline(lines.join(" "))}</p>`);
  }
  return out.join("");
}
