"use strict";
(() => {
  const post = (message) => webkit.messageHandlers.multishell.postMessage(message);
  const matches = new Highlight();
  const selected = new Highlight();
  CSS.highlights.set("multishell-find", matches);
  CSS.highlights.set("multishell-find-selected", selected);

  // In document order, each with where it starts in the text posted, in UTF-16 units.
  let textNodes = null;

  function pageText() {
    textNodes = [];
    let start = 0;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      textNodes.push({ node, start });
      start += node.data.length;
    }
    return textNodes.map(({ node }) => node.data).join("");
  }

  function placeOf(offset) {
    let low = 0;
    let high = textNodes.length - 1;
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if (textNodes[middle].start <= offset) low = middle; else high = middle - 1;
    }
    const { node, start } = textNodes[low];
    return [node, Math.min(offset - start, node.data.length)];
  }

  function rangeOf([start, end]) {
    const range = new Range();
    range.setStart(...placeOf(start));
    range.setEnd(...placeOf(end));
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

  function reveal(range) {
    revealSideways(range);
    const box = range.getBoundingClientRect();
    if (box.top < 0 || box.bottom > innerHeight) scrollBy(0, box.top - innerHeight / 2);
  }

  globalThis.multishell = {
    paintFind(found, chosen, reveals) {
      matches.clear();
      selected.clear();
      if (!textNodes?.length) return;
      found.forEach((match, index) => {
        (index === chosen ? selected : matches).add(rangeOf(match));
      });
      if (reveals && found[chosen]) reveal(rangeOf(found[chosen]));
    },
  };

  // Once settled, so a fling sends one offset and not sixty a second.
  const SETTLE_MILLISECONDS = 100;
  let settling = null;
  addEventListener("scroll", () => {
    clearTimeout(settling);
    settling = setTimeout(() => post(`scrolled ${scrollY}`), SETTLE_MILLISECONDS);
  }, { passive: true });

  addEventListener("load", () => post(`text ${pageText()}`));

  // The second frame starts once the first is on its way to the screen.
  requestAnimationFrame(() => requestAnimationFrame(() => post("painted")));
})();
