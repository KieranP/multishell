import WebKit

/// The app's own script on a rendered page, in a world the page cannot reach: its text for
/// find, the find's matches painted as highlights, and its scroll. The page runs none.
@MainActor
enum RenderedPageScript {
  static let world = WKContentWorld.defaultClient
  static let scrollMessage = "multishellScroll"
  /// After a scroll settles, so a fling sends one offset rather than sixty a second.
  private static let scrollSettleMilliseconds = 100

  static var userScript: WKUserScript {
    WKUserScript(
      source: source,
      injectionTime: .atDocumentEnd,
      forMainFrameOnly: true,
      in: world,
    )
  }

  /// Text nodes in document order with where each starts, the offsets the model's
  /// matches count in; JavaScript strings count UTF-16 units as the model does.
  private static let source = """
    "use strict";
    (() => {
      const matches = new Highlight();
      const selected = new Highlight();
      CSS.highlights.set("multishell-find", matches);
      CSS.highlights.set("multishell-find-selected", selected);
      let entries = null;

      function textEntries() {
        if (entries) return entries;
        entries = [];
        let start = 0;
        const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
          entries.push({ node, start });
          start += node.data.length;
        }
        return entries;
      }

      function position(offset) {
        const list = textEntries();
        let low = 0;
        let high = list.length - 1;
        while (low < high) {
          const middle = (low + high + 1) >> 1;
          if (list[middle].start <= offset) low = middle; else high = middle - 1;
        }
        const entry = list[low];
        return { node: entry.node, offset: Math.min(offset - entry.start, entry.node.data.length) };
      }

      function rangeOf([start, end]) {
        const from = position(start);
        const to = position(end);
        const range = new Range();
        range.setStart(from.node, from.offset);
        range.setEnd(to.node, to.offset);
        return range;
      }

      function revealSideways(range) {
        let block = range.startContainer.parentElement;
        while (block && block !== document.body && block.scrollWidth <= block.clientWidth) {
          block = block.parentElement;
        }
        if (!block || block === document.body) return;
        const box = range.getBoundingClientRect();
        const frame = block.getBoundingClientRect();
        if (box.left < frame.left || box.right > frame.right) {
          block.scrollLeft += box.left - frame.left - frame.width / 2;
        }
      }

      let scrollTimer = null;
      window.addEventListener("scroll", () => {
        clearTimeout(scrollTimer);
        scrollTimer = setTimeout(() => {
          window.webkit.messageHandlers.\(scrollMessage).postMessage(window.scrollY);
        }, \(scrollSettleMilliseconds));
      }, { passive: true });

      window.multishell = {
        text() {
          return textEntries().map((entry) => entry.node.data).join("");
        },
        paint(found, chosen, reveals) {
          matches.clear();
          selected.clear();
          if (textEntries().length === 0) return;
          found.forEach((match, index) => (index === chosen ? selected : matches).add(rangeOf(match)));
          if (!reveals || chosen === null || !found[chosen]) return;
          const range = rangeOf(found[chosen]);
          revealSideways(range);
          const box = range.getBoundingClientRect();
          if (box.top < 0 || box.bottom > window.innerHeight) {
            window.scrollBy(0, box.top - window.innerHeight / 2);
          }
        },
      };
    })();
    """
}
