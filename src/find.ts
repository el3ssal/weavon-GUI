/**
 * In-document find helpers for the Reader.
 *
 * `findMatches` works on plain text (the Source tab). `highlightPreviewHtml`
 * wraps matches in the engine-rendered HTML (the Preview tab, shown in a
 * sandboxed iframe) without executing anything: it parses with DOMParser,
 * wraps text-node matches in <mark>, and serializes back. The active match
 * gets `autofocus` so the browser scrolls it into view on load — the iframe
 * is sandboxed with an opaque origin, so the parent cannot scroll it.
 */

export interface FindMatch {
  start: number;
  end: number;
}

/** All non-overlapping match offsets of `query` in `text`. */
export function findMatches(text: string, query: string, caseSensitive: boolean): FindMatch[] {
  if (!query) return [];
  const haystack = caseSensitive ? text : text.toLowerCase();
  const needle = caseSensitive ? query : query.toLowerCase();
  const matches: FindMatch[] = [];
  let from = 0;
  for (;;) {
    const at = haystack.indexOf(needle, from);
    if (at === -1) break;
    matches.push({ start: at, end: at + needle.length });
    from = at + Math.max(needle.length, 1);
  }
  return matches;
}

const PREVIEW_FIND_STYLE = `
mark.weavon-find { background: #ffe58a; color: #1a1a1c; border-radius: 2px; padding: 0 1px; }
mark.weavon-find-active { background: #ffb020; outline: 2px solid #b45309; }
`;

/**
 * Return `html` with query matches wrapped in <mark>, plus the match count.
 * Returns the original html and 0 when there is nothing to highlight.
 */
export function highlightPreviewHtml(
  html: string,
  query: string,
  caseSensitive: boolean,
  activeIndex: number,
): { html: string; count: number } {
  if (!query) return { html, count: 0 };
  const doc = new DOMParser().parseFromString(html, "text/html");
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      const parent = node.parentElement;
      if (!parent || parent.closest("script, style, mark")) {
        return NodeFilter.FILTER_REJECT;
      }
      return node.nodeValue && findMatches(node.nodeValue, query, caseSensitive).length > 0
        ? NodeFilter.FILTER_ACCEPT
        : NodeFilter.FILTER_REJECT;
    },
  });
  const textNodes: Text[] = [];
  let current: Node | null;
  while ((current = walker.nextNode()) !== null) textNodes.push(current as Text);

  let count = 0;
  for (const node of textNodes) {
    const text = node.nodeValue ?? "";
    const matches = findMatches(text, query, caseSensitive);
    if (matches.length === 0) continue;
    const fragment = doc.createDocumentFragment();
    let last = 0;
    for (const match of matches) {
      if (match.start > last) fragment.append(text.slice(last, match.start));
      const mark = doc.createElement("mark");
      mark.className = count === activeIndex ? "weavon-find weavon-find-active" : "weavon-find";
      if (count === activeIndex) mark.setAttribute("autofocus", "");
      mark.textContent = text.slice(match.start, match.end);
      fragment.append(mark);
      last = match.end;
      count += 1;
    }
    if (last < text.length) fragment.append(text.slice(last));
    node.replaceWith(fragment);
  }
  if (count === 0) return { html, count: 0 };

  const style = doc.createElement("style");
  style.textContent = PREVIEW_FIND_STYLE;
  doc.head.append(style);
  return { html: `<!DOCTYPE html>\n${doc.documentElement.outerHTML}`, count };
}
