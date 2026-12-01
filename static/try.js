// Customer view helper (M5b). Presentation only: every answer comes from
// the server, so this file holds no rules of its own. Without it the page
// still works: every tap is a plain link (M5a).
//
// A tap on a color or a part fetches the very address the link points to.
// The server answers with the page as it would show it (after a part tap,
// it redirects to the clean address, and fetch follows that), and the
// parts of the page marked `data-swap` are replaced by the new ones. The
// address bar follows with history.pushState, so Back still undoes a tap
// and the address can still be shared. A refusal ("Hardware doesn't come
// in Juniper…") keeps the address as it was.
"use strict";

(() => {
  const page = document.querySelector(".try");
  if (!page) return;

  let latest = 0; // only the newest answer counts

  // Fetch `url`, swap the changed parts in; push it to the history unless
  // it's a refusal or a Back/Forward. `focusKey`: what to focus afterwards.
  async function go(url, { push = true, focusKey = null } = {}) {
    const asked = ++latest;
    page.classList.add("busy");
    try {
      const reply = await fetch(url, { headers: { Accept: "text/html" } });
      if (!reply.ok) throw new Error(String(reply.status));
      const html = new DOMParser().parseFromString(await reply.text(), "text/html");
      if (asked !== latest) return;
      for (const part of html.querySelectorAll("[data-swap]")) {
        document.getElementById(part.id)?.replaceWith(part);
      }
      // The hint and the message are live regions: change their words in
      // place, so screen readers announce them.
      for (const id of ["try-hint", "try-message"]) {
        const now = html.getElementById(id);
        const here = document.getElementById(id);
        if (now && here) here.innerHTML = now.innerHTML;
      }
      const refused = Boolean(html.querySelector("#try-message :not(:empty)"));
      const address = new URL(reply.url);
      if (push && !refused) history.pushState(null, "", address.pathname + address.search);
      if (focusKey) document.querySelector(`[data-focus="${CSS.escape(focusKey)}"]`)?.focus();
    } catch {
      location.href = url; // fall back to a plain page load
    } finally {
      if (asked === latest) page.classList.remove("busy");
    }
  }

  // Taps on links to this same product: colors, parts (drawing or list),
  // "Start over". Links elsewhere (other products) load normally.
  page.addEventListener("click", (event) => {
    const link = event.target.closest("a[href]");
    if (!link || event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
    const target = new URL(link.href, location.href);
    if (target.origin !== location.origin || target.pathname !== location.pathname) return;
    event.preventDefault();
    go(target.href, { focusKey: link.dataset.focus ?? null });
  });

  // Back and Forward: show that address's colors.
  window.addEventListener("popstate", () => go(location.href, { push: false }));
})();
