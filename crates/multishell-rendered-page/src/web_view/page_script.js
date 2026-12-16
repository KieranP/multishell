"use strict";
(() => {
  const post = (message) => webkit.messageHandlers.multishell.postMessage(message);

  // Once settled, so a fling sends one offset and not sixty a second.
  const SETTLE_MILLISECONDS = 100;
  let settling = null;
  addEventListener("scroll", () => {
    clearTimeout(settling);
    settling = setTimeout(() => post(`scrolled ${scrollY}`), SETTLE_MILLISECONDS);
  }, { passive: true });

  // The second frame starts once the first is on its way to the screen.
  requestAnimationFrame(() => requestAnimationFrame(() => post("painted")));
})();
