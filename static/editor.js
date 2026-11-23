// Template editor helpers (M4c). Presentation only: every drawing and every
// check comes from the server, so this file holds no rules of its own.
// Without it the page still works (the Preview button and plain forms).
//
// 1. Live preview: as the maker types, the shapes form is sent to
//    POST /templates/{id}/shapes/preview, which answers with the right-hand
//    panel as HTML. Each part of the panel has `data-live` and an id; the
//    parts in the reply replace the ones on the page.
// 2. Greyed-out boxes: when a row's shape or color changes, grey out the
//    boxes it doesn't use. Which boxes each choice uses is written into the
//    page by the server (`data-uses` on each option).
// 3. Click a shape in the drawing to jump to its row; a row being edited
//    outlines its shape. The server says which row drew each shape
//    (`data-rows` on the drawing, `data-piece` on each shape).
// 4. Leaving the page with unsaved shapes asks first. "Unsaved" is the
//    server's call: its panel shows the "Not saved yet" note.
"use strict";

(() => {
  const form = document.querySelector("form.shapes-form");
  if (!form) return;
  form.classList.add("live"); // the Preview button isn't needed any more

  // --- 1. Live preview ---------------------------------------------------

  const DELAY_MS = 150; // wait for a pause in typing
  let timer = null;
  let latest = 0; // replies can arrive out of order: only the newest counts

  async function refresh() {
    const asked = ++latest;
    try {
      const reply = await fetch(form.dataset.preview, {
        method: "POST",
        body: new URLSearchParams(new FormData(form)),
      });
      if (!reply.ok || asked !== latest) return;
      const html = new DOMParser().parseFromString(await reply.text(), "text/html");
      for (const part of html.querySelectorAll("[data-live]")) {
        document.getElementById(part.id)?.replaceWith(part);
      }
      outline(currentRow);
    } catch {
      // Offline or the server stopped: the Preview button still works.
      form.classList.remove("live");
    }
  }

  form.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(refresh, DELAY_MS);
  });

  // --- 2. Greyed-out boxes -----------------------------------------------

  function markUnused(row) {
    const uses = [...row.querySelectorAll("select")]
      .flatMap((select) => (select.selectedOptions[0]?.dataset.uses ?? "").split(" "));
    for (const box of row.querySelectorAll("[data-field]")) {
      box.classList.toggle("unused", !uses.includes(box.dataset.field));
    }
  }

  form.addEventListener("change", (event) => {
    const row = event.target.closest("li.piece");
    if (row && event.target.matches("select")) markUnused(row);
  });

  // --- 3. Shapes ↔ rows --------------------------------------------------

  let currentRow = null;

  // The row index each drawn shape came from, in drawing order.
  function rowsOfPieces() {
    const drawing = document.getElementById("live-drawing");
    return (drawing?.dataset.rows ?? "").split(" ").filter(Boolean).map(Number);
  }

  // Outline the shape drawn by row `index` (or none).
  function outline(index) {
    const rows = rowsOfPieces();
    for (const path of document.querySelectorAll("#live-drawing [data-piece]")) {
      path.classList.toggle("picked", rows[Number(path.dataset.piece)] === index);
    }
  }

  form.addEventListener("focusin", (event) => {
    const row = event.target.closest("li.piece");
    currentRow = row ? Number(row.id.replace("piece-", "")) : null;
    outline(currentRow);
  });

  document.querySelector(".editor-preview").addEventListener("click", (event) => {
    const shape = event.target.closest("[data-piece]");
    if (!shape) return;
    const index = rowsOfPieces()[Number(shape.dataset.piece)];
    const row = document.getElementById(`piece-${index}`);
    if (!row) return;
    row.scrollIntoView({ behavior: "smooth", block: "center" });
    row.querySelector("input[type=text]")?.focus({ preventScroll: true });
    row.classList.remove("flash");
    void row.offsetWidth; // restart the animation
    row.classList.add("flash");
  });
  // After "Add a shape" or an arrow, the page comes back at `#piece-N`:
  // put the cursor in that row, which also outlines its shape.
  const landed = location.hash.match(/^#piece-(\d+)$/);
  if (landed) {
    document.querySelector(`${landed[0]} input[type=text]`)?.focus({ preventScroll: true });
  }

  // --- 4. Don't lose unsaved shapes --------------------------------------

  let submitting = false;
  // Any button of the shapes form (Save, Add, an arrow) sends the rows on.
  form.addEventListener("submit", () => { submitting = true; });
  window.addEventListener("beforeunload", (event) => {
    if (!submitting && document.querySelector("#live-status .unsaved")) {
      event.preventDefault(); // the browser asks "Leave page?"
      event.returnValue = ""; // the same, for older browsers
    }
  });
})();
