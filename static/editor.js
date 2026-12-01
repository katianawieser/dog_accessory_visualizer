// Template editor helpers (M4c, M4d). Presentation only: every drawing and
// every check comes from the server, so this file holds no rules of its own.
// Without it the page still works (the Preview button and plain forms).
//
// The shapes form is the single source of truth on the page. Everything
// here either reads it, or writes into its boxes exactly as a person typing
// would; the server then redraws from it.
//
// 1. Live preview: as the maker types, the shapes form is sent to
//    POST /templates/{id}/shapes/preview, which answers with the right-hand
//    panel as HTML. Each part of the panel has `data-live` and an id; the
//    parts in the reply replace the ones on the page.
// 2. Greyed-out boxes: when a row's shape or color changes, grey out the
//    boxes it doesn't use. Which boxes each choice uses is written into the
//    page by the server (`data-uses` on each option).
// 3. Selection: click a shape (or work in its row) to select it; it's
//    outlined, with a resize handle. The server says which row drew each
//    shape (`data-rows` on the drawing, `data-piece` on each shape).
// 4. Drag and drop (M4d): drag a shape to move it, drag its handle to
//    resize it; arrow keys nudge it. The shape follows the pointer on
//    screen; on release its X/Y (or size) boxes get the new numbers.
// 5. Keyboard, as in ShapeKit: Delete removes the selected shape, Cmd/Ctrl+Z
//    undoes, Cmd/Ctrl+C then V duplicates. Never while typing in a box.
// 6. A bigger drawing, for small parts like rivets.
// 7. Leaving the page with unsaved shapes asks first. "Unsaved" is the
//    server's call: its panel shows the "Not saved yet" note.
//
// 8. Components (M4f-2): click a component's shape to select it (all its
//    shapes outlined, its row found); drag it to slide it along the strap,
//    as one. It snaps to the strap's ends and split and to other
//    components (a dashed guide shows which) when within a few pixels, else
//    to every 5. Arrow keys along the strap nudge it, Delete removes it.
//    The drop writes its "Along the strap" box; Rust redraws. Which way the
//    strap runs, where it starts and the snap points come from the server
//    (`data-axis`, `data-origin`, `data-snap` on the drawing); the only
//    rule here is "nearest point within reach", which depends on the
//    drawing's zoom on screen.
//
// 9. Trying colors (M5c): click a color under the drawing, then a part of
//    the drawing, as on the customer page. While a color is in hand
//    (`#live-try[data-picked]`, the server's call), a click on a part paints
//    it instead of selecting it; Esc puts the color down. The script only
//    sends what was clicked (`try_pick`, `try_tap`, `try_drop`) with the
//    preview; the state and every rule live on the server (`Trial`).
//
// Component rows (M4f) are part of the same form but sit in their own
// section of the page, joined to it by `form="shapes-form"`. Events from
// them don't bubble through the <form> element, so the listeners below
// listen on the document and keep only events from this form's boxes.
"use strict";

(() => {
  const form = document.querySelector("form.shapes-form");
  if (!form) return;
  form.classList.add("live"); // the Preview button isn't needed any more

  // Listen for `type` on any box of the form, inside the <form> or not.
  const ROWS = "li.piece, li.component";
  const onForm = (type, handler) =>
    document.addEventListener(type, (event) => {
      if (event.target === form || event.target.form === form) handler(event);
    });

  // --- Reading and writing the form --------------------------------------

  const box = (row, field) => form.elements[`piece_${field}_${row}`];
  const number = (row, field) => Number(box(row, field)?.value);
  const isCircle = (row) => box(row, "shape")?.value === "circle";
  const rowElement = (row) => document.getElementById(`piece-${row}`);

  // Put numbers into a row's boxes, kept to what the boxes accept (their
  // own min/max, written by the server), then tell the form it changed.
  function write(row, values) {
    for (const [field, value] of Object.entries(values)) {
      const input = box(row, field);
      const low = Number(input.min || 0);
      const high = Number(input.max || Infinity);
      input.value = String(Math.min(high, Math.max(low, Math.round(value))));
    }
    form.dispatchEvent(new Event("input", { bubbles: true }));
  }

  // The shape's box in template units: {x, y, w, h} (a circle's bounding box).
  function bounds(row) {
    if (isCircle(row)) {
      const r = number(row, "r");
      return { x: number(row, "x") - r, y: number(row, "y") - r, w: 2 * r, h: 2 * r };
    }
    return { x: number(row, "x"), y: number(row, "y"), w: number(row, "w"), h: number(row, "h") };
  }

  // --- 1. Live preview ---------------------------------------------------

  const DELAY_MS = 150; // wait for a pause in typing
  let timer = null;
  let latest = 0; // replies can arrive out of order: only the newest counts

  // `extra`: [name, value] pairs sent once with the form (trying colors).
  async function refresh(extra = []) {
    const asked = ++latest;
    try {
      const body = new URLSearchParams(new FormData(form));
      for (const [name, value] of extra) body.append(name, value);
      const reply = await fetch(form.dataset.preview, { method: "POST", body });
      // While dragging, don't swap the drawing out from under the pointer;
      // the drop sends the form again anyway.
      if (!reply.ok || asked !== latest || drag) return;
      const html = new DOMParser().parseFromString(await reply.text(), "text/html");
      for (const part of html.querySelectorAll("[data-live]")) {
        document.getElementById(part.id)?.replaceWith(part);
      }
      showPainting();
      showSelection();
    } catch {
      // Offline or the server stopped: the Preview button still works.
      form.classList.remove("live");
    }
  }

  onForm("input", () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      record();
      refresh();
    }, DELAY_MS);
  });

  // --- 2. Greyed-out boxes -----------------------------------------------

  function markUnused(row) {
    const uses = [...row.querySelectorAll("select")]
      .flatMap((select) => (select.selectedOptions[0]?.dataset.uses ?? "").split(" "));
    for (const field of row.querySelectorAll("[data-field]")) {
      field.classList.toggle("unused", !uses.includes(field.dataset.field));
    }
  }

  onForm("change", (event) => {
    const row = event.target.closest(ROWS);
    if (row && event.target.matches("select")) markUnused(row);
    if (row && event.target.matches("[name^=piece_remove_], [name^=comp_remove_]")) {
      row.classList.toggle("removing", event.target.checked);
    }
  });

  // --- 3. Selection ------------------------------------------------------

  const SVG = "http://www.w3.org/2000/svg";
  const HANDLE_PX = 14; // the resize handle's size on screen
  let selected = null; // a shape's row index
  let selectedComponent = null; // a component's row index (M4f-2)

  const svg = () => document.querySelector("#live-drawing svg");

  // The row index each drawn shape came from, in drawing order.
  function rowsOfPieces() {
    const drawing = document.getElementById("live-drawing");
    return (drawing?.dataset.rows ?? "").split(" ").filter(Boolean).map(Number);
  }

  const pathOf = (row) => {
    const piece = rowsOfPieces().indexOf(row);
    return piece < 0 ? null : document.querySelector(`#live-drawing [data-piece="${piece}"]`);
  };

  // --- Components in the drawing (M4f-2) ---
  const drawingData = () => document.getElementById("live-drawing")?.dataset ?? {};
  const numbers = (text) => (text ?? "").split(" ").filter(Boolean).map(Number);
  // For each drawn component (`data-component`), its row in the form.
  const rowsOfComponents = () => numbers(drawingData().components);
  const horizontal = () => drawingData().axis !== "vertical";
  const compBox = (row, field) => form.elements[`comp_${field}_${row}`];
  const isStrap = (row) => compBox(row, "kind")?.value === "strap";

  // Every path a component drew, with the dark edges of its rings.
  function pathsOfComponent(row) {
    const drawn = rowsOfComponents().indexOf(row);
    if (drawn < 0) return [];
    const paths = [...document.querySelectorAll(`#live-drawing [data-component="${drawn}"]`)];
    const edges = paths
      .map((p) => p.previousElementSibling)
      .filter((e) => e?.classList.contains("ring-edge"));
    return [...paths, ...edges];
  }

  // Put a component's place along the strap into its box (never below 0).
  function writeAt(row, at) {
    const input = compBox(row, "at");
    if (!input) return;
    input.value = String(Math.min(Number(input.max || Infinity), Math.max(0, Math.round(at))));
    form.dispatchEvent(new Event("input", { bubbles: true }));
  }

  const SNAP_PX = 8; // within this many screen pixels, snap to a point
  const STEP = 5; // otherwise, to every 5 (mm)

  // Where a component dragged to `at` lands: the nearest snap point of
  // another component (or the strap) within reach, else the nearest 5.
  // Returns {at, guide}: guide is the snap point, or null.
  function snapped(row, at) {
    const own = rowsOfComponents().indexOf(row);
    const reach = SNAP_PX * unitsPerPixel();
    let best = null;
    for (const pair of (drawingData().snap ?? "").split(" ").filter(Boolean)) {
      const [component, point] = pair.split(":").map(Number);
      if (component === own) continue;
      if (Math.abs(point - at) <= reach && (best === null || Math.abs(point - at) < Math.abs(best - at))) {
        best = point;
      }
    }
    if (best !== null) return { at: best, guide: best };
    return { at: Math.max(0, Math.round(at / STEP) * STEP), guide: null };
  }

  // A dashed line across the strap at `at`, showing what it snapped to.
  function drawGuide(at) {
    const overlay = svg()?.querySelector("g.overlay");
    if (!overlay) return;
    overlay.querySelector(".guide")?.remove();
    if (at === null) return;
    const [ox, oy] = numbers(drawingData().origin);
    const view = svg().viewBox.baseVal;
    const line = document.createElementNS(SVG, "line");
    line.setAttribute("class", "guide");
    if (horizontal()) {
      line.setAttribute("x1", ox + at);
      line.setAttribute("x2", ox + at);
      line.setAttribute("y1", 0);
      line.setAttribute("y2", view.height);
    } else {
      line.setAttribute("y1", oy + at);
      line.setAttribute("y2", oy + at);
      line.setAttribute("x1", 0);
      line.setAttribute("x2", view.width);
    }
    overlay.append(line);
  }

  // Template units per screen pixel (the drawing is scaled to fit).
  const unitsPerPixel = () => 1 / (svg()?.getScreenCTM()?.a || 1);

  function select(row) {
    selected = row;
    selectedComponent = null;
    showSelection();
  }

  function selectComponent(row) {
    selected = null;
    selectedComponent = row;
    showSelection();
  }

  // Draw the canvas edge, outline the selected shape and put a resize
  // handle on its corner. (Shapes past the edge stay visible in the editor,
  // so the edge shows where "past the edge" starts.)
  function showSelection() {
    const rows = rowsOfPieces();
    for (const path of document.querySelectorAll("#live-drawing [data-piece]")) {
      path.classList.toggle("picked", rows[Number(path.dataset.piece)] === selected);
    }
    if (selectedComponent !== null) {
      for (const path of pathsOfComponent(selectedComponent)) {
        if (!path.classList.contains("ring-edge")) path.classList.add("picked");
      }
    }
    if (!svg()) return;
    svg().querySelector("g.edge")?.remove();
    svg().querySelector("g.overlay")?.remove();
    const edge = document.createElementNS(SVG, "g");
    edge.setAttribute("class", "edge");
    const view = svg().viewBox.baseVal;
    const canvas = document.createElementNS(SVG, "rect");
    canvas.setAttribute("width", view.width);
    canvas.setAttribute("height", view.height);
    edge.append(canvas);
    svg().prepend(edge);
    // An empty overlay for a component: the snap guide goes in it.
    if (selectedComponent !== null) {
      const overlay = document.createElementNS(SVG, "g");
      overlay.setAttribute("class", "overlay");
      svg().append(overlay);
    }
    if (selected === null || !pathOf(selected)) return;
    const b = bounds(selected);
    const size = HANDLE_PX * unitsPerPixel();
    const overlay = document.createElementNS(SVG, "g");
    overlay.setAttribute("class", "overlay");
    const handle = document.createElementNS(SVG, "rect");
    handle.setAttribute("class", "handle");
    handle.setAttribute("x", b.x + b.w - size / 2);
    handle.setAttribute("y", b.y + b.h - size / 2);
    handle.setAttribute("width", size);
    handle.setAttribute("height", size);
    overlay.append(handle);
    svg().append(overlay);
  }

  onForm("focusin", (event) => {
    const row = event.target.closest("li.piece");
    if (row) select(Number(row.id.replace("piece-", "")));
    const component = event.target.closest("li.component");
    if (component) selectComponent(Number(component.dataset.componentRow));
  });

  // Scroll a row into view and flash it: a shape's row, or with
  // `component` true, a component's.
  function showRow(row, component = false) {
    const element = document.getElementById(component ? `comp-${row}` : `piece-${row}`);
    if (!element) return;
    element.scrollIntoView({ behavior: "smooth", block: "nearest" });
    element.classList.remove("flash");
    void element.offsetWidth; // restart the animation
    element.classList.add("flash");
  }

  // After "Add a shape", a duplicate or an arrow, the page comes back at
  // `#piece-N`: put the cursor in that row, which also selects its shape.
  // After a tray button, at `#comp-N`: put the cursor in the new component.
  const landed = location.hash.match(/^#(piece|comp)-(\d+)$/);
  if (landed) {
    document.getElementById(`${landed[1]}-${landed[2]}`)
      ?.querySelector("input[type=text]")?.focus({ preventScroll: true });
  }
  showSelection();

  // --- 4. Drag and drop --------------------------------------------------

  const MOVE_PX = 3; // less than this is a click, not a drag
  let drag = null;

  function toUnits(event) {
    const point = new DOMPoint(event.clientX, event.clientY);
    return point.matrixTransform(svg().getScreenCTM().inverse());
  }

  const preview = document.querySelector(".editor-preview");

  preview.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !svg()?.contains(event.target)) return;
    // A color in hand: a click on a part paints it (section 9).
    if (painting()) {
      event.preventDefault();
      const part = event.target.closest("[data-zone]")?.dataset.zone;
      if (part) refresh([["try_tap", part]]);
      return;
    }
    const onHandle = event.target.closest(".handle");
    const shape = event.target.closest("[data-piece]");
    if (!onHandle && !shape) {
      select(null); // clicked the empty canvas
      return;
    }
    const row = onHandle ? selected : rowsOfPieces()[Number(shape.dataset.piece)];
    // A component's shape has no shape row (-1): it moves its component.
    if (!onHandle && shape.dataset.component !== undefined) {
      startComponentDrag(event, rowsOfComponents()[Number(shape.dataset.component)]);
      return;
    }
    if (row === undefined || row < 0) {
      select(null);
      return;
    }
    // Leave any box, so arrow keys and Delete act on the shape.
    document.activeElement?.blur();
    select(row);
    const start = toUnits(event);
    drag = {
      row,
      resize: Boolean(onHandle),
      start,
      startX: event.clientX,
      startY: event.clientY,
      moved: false,
      bounds: bounds(row),
      dx: 0,
      dy: 0,
    };
    svg().setPointerCapture(event.pointerId);
    event.preventDefault();
  });

  // Pick up a component (by its row). The strap is selected but stays put:
  // everything else is placed along it.
  function startComponentDrag(event, row) {
    if (row === undefined) return;
    document.activeElement?.blur();
    selectComponent(row);
    drag = {
      component: row,
      fixed: isStrap(row),
      start: toUnits(event),
      startX: event.clientX,
      startY: event.clientY,
      startAt: Number(compBox(row, "at")?.value),
      moved: false,
      at: null,
    };
    svg().setPointerCapture(event.pointerId);
    event.preventDefault();
  }

  // Slide every shape of the dragged component along the strap, snapped.
  function moveComponent(now) {
    const along = horizontal() ? now.x - drag.start.x : now.y - drag.start.y;
    const { at, guide } = snapped(drag.component, drag.startAt + along);
    drag.at = at;
    const by = at - drag.startAt;
    const moveBy = horizontal() ? `translate(${by} 0)` : `translate(0 ${by})`;
    for (const path of pathsOfComponent(drag.component)) path.setAttribute("transform", moveBy);
    drawGuide(guide);
  }

  preview.addEventListener("pointermove", (event) => {
    if (!drag) return;
    if (!drag.moved && Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < MOVE_PX) {
      return;
    }
    if (drag.fixed) return;
    drag.moved = true;
    const now = toUnits(event);
    if (drag.component !== undefined) {
      moveComponent(now);
      return;
    }
    drag.dx = now.x - drag.start.x;
    drag.dy = now.y - drag.start.y;
    if (drag.resize) {
      drawResizeOutline();
    } else {
      // Slide the drawn shape and its handle; the real redraw comes on drop.
      const moveBy = `translate(${drag.dx} ${drag.dy})`;
      pathOf(drag.row)?.setAttribute("transform", moveBy);
      svg().querySelector("g.overlay")?.setAttribute("transform", moveBy);
    }
  });

  // The new size of a resize drag `d`, in the boxes' terms.
  function resized(d) {
    const { row, bounds: b, dx, dy } = d;
    if (isCircle(row)) {
      const r = Math.max(1, b.w / 2 + (dx + dy) / 2);
      return { r };
    }
    return { w: Math.max(1, b.w + dx), h: Math.max(1, b.h + dy) };
  }

  // A dashed box showing the new size; the shape is redrawn by Rust on drop
  // (stretching the drawn shape would bend rounded ends and triangles).
  function drawResizeOutline() {
    const overlay = svg().querySelector("g.overlay");
    if (!overlay) return;
    overlay.querySelector(".resize-outline")?.remove();
    const size = resized(drag);
    const b = drag.bounds;
    const outline = document.createElementNS(SVG, "rect");
    outline.setAttribute("class", "resize-outline");
    if (size.r !== undefined) {
      const cx = b.x + b.w / 2;
      const cy = b.y + b.h / 2;
      outline.setAttribute("x", cx - size.r);
      outline.setAttribute("y", cy - size.r);
      outline.setAttribute("width", 2 * size.r);
      outline.setAttribute("height", 2 * size.r);
    } else {
      outline.setAttribute("x", b.x);
      outline.setAttribute("y", b.y);
      outline.setAttribute("width", size.w);
      outline.setAttribute("height", size.h);
    }
    overlay.prepend(outline);
  }

  function endDrag() {
    if (!drag) return;
    const finished = drag;
    drag = null;
    if (finished.component !== undefined) {
      drawGuide(null);
      if (!finished.moved) showRow(finished.component, true); // a click
      else if (finished.at !== finished.startAt) writeAt(finished.component, finished.at);
      else refresh(); // dropped where it was: put the drawing back
      return;
    }
    if (!finished.moved) {
      if (!finished.resize) showRow(finished.row); // a click: show its row
      return;
    }
    if (finished.resize) {
      write(finished.row, resized(finished));
    } else {
      write(finished.row, {
        x: number(finished.row, "x") + finished.dx,
        y: number(finished.row, "y") + finished.dy,
      });
    }
  }

  preview.addEventListener("pointerup", endDrag);
  preview.addEventListener("pointercancel", () => {
    drag = null;
    refresh(); // put the drawing back as the form says
  });

  // --- 5. Keyboard (like ShapeKit) ---------------------------------------

  // Undo history: a snapshot of the shapes form after every change.
  // It covers changes since the page loaded (Add, Duplicate and the arrows
  // reload the page, and with it the history).
  function snapshot() {
    return JSON.stringify(
      [...form.elements]
        .filter((e) => e.name?.startsWith("piece_") || e.name?.startsWith("comp_"))
        .map((e) => [e.name, e.type === "checkbox" ? e.checked : e.value]),
    );
  }
  const history = [snapshot()];
  function record() {
    const now = snapshot();
    if (now !== history[history.length - 1]) history.push(now);
  }

  function undo() {
    if (history.length < 2) return;
    history.pop();
    for (const [name, value] of JSON.parse(history[history.length - 1])) {
      const element = form.elements[name];
      if (!element) continue;
      if (element.type === "checkbox") {
        element.checked = value;
        element.closest(ROWS)?.classList.toggle("removing", value);
      } else {
        element.value = value;
      }
    }
    document.querySelectorAll(ROWS).forEach(markUnused);
    refresh();
  }

  let copied = null; // row index to duplicate on paste

  const typing = () => document.activeElement?.matches("input, select, textarea");

  document.addEventListener("keydown", (event) => {
    if (typing()) return; // keys belong to the box being typed in
    if (event.key === "Escape" && painting()) {
      refresh([["try_drop", "on"]]);
      return;
    }
    const command = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();

    if (command && key === "z") {
      event.preventDefault();
      undo();
      return;
    }
    if (command && key === "v" && copied !== null) {
      const duplicate = rowElement(copied)?.querySelector("button[name=duplicate]");
      if (duplicate) {
        event.preventDefault();
        form.requestSubmit(duplicate); // the server makes the copy
      }
      return;
    }
    if (selectedComponent !== null) {
      componentKey(event, command);
      return;
    }
    if (selected === null || !pathOf(selected)) return;

    if (command && key === "c" && !window.getSelection()?.toString()) {
      copied = selected;
      return;
    }
    const step = event.shiftKey ? 10 : 1;
    const nudges = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    if (nudges[event.key] && !command) {
      event.preventDefault();
      const [dx, dy] = nudges[event.key];
      write(selected, { x: number(selected, "x") + dx, y: number(selected, "y") + dy });
    } else if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      const remove = box(selected, "remove");
      remove.checked = true;
      remove.dispatchEvent(new Event("change", { bubbles: true }));
      form.dispatchEvent(new Event("input", { bubbles: true }));
      select(null);
    } else if (event.key === "Escape") {
      select(null);
    }
  });

  // Arrow keys along the strap nudge the selected component (Shift: by 10);
  // Delete ticks its Remove box (the strap has none); Escape lets go.
  function componentKey(event, command) {
    const row = selectedComponent;
    const step = event.shiftKey ? 10 : 1;
    const nudges = horizontal()
      ? { ArrowLeft: -step, ArrowRight: step }
      : { ArrowUp: -step, ArrowDown: step };
    if (nudges[event.key] !== undefined && !command && !isStrap(row)) {
      event.preventDefault();
      writeAt(row, Number(compBox(row, "at").value) + nudges[event.key]);
    } else if (event.key === "Delete" || event.key === "Backspace") {
      const remove = compBox(row, "remove");
      if (!remove) return;
      event.preventDefault();
      remove.checked = true;
      remove.dispatchEvent(new Event("change", { bubbles: true }));
      form.dispatchEvent(new Event("input", { bubbles: true }));
      select(null);
    } else if (event.key === "Escape") {
      select(null);
    }
  }

  // --- 9. Trying colors ---------------------------------------------------

  const painting = () => Boolean(document.querySelector("#live-try[data-picked]"));
  const editorBox = document.querySelector(".editor");
  function showPainting() {
    editorBox?.classList.toggle("painting", painting());
    if (painting()) select(null); // no selection handles while painting
  }

  // The color buttons are replaced with the panel, so listen on the page.
  document.addEventListener("click", (event) => {
    const button = event.target.closest("[data-try-color]");
    if (!button || button.disabled) return;
    refresh([["try_pick_palette", button.dataset.tryPalette], ["try_pick", button.dataset.tryColor]]);
  });
  showPainting();

  // --- 6. A bigger drawing -----------------------------------------------

  const editor = document.querySelector(".editor");
  const toggle = document.querySelector(".size-toggle");
  if (toggle && editor) {
    const setBig = (big) => {
      editor.classList.toggle("big", big);
      toggle.textContent = big ? "Smaller drawing" : "Bigger drawing";
      toggle.setAttribute("aria-pressed", String(big));
      try { localStorage.setItem("editor-big", big ? "1" : ""); } catch { /* private window */ }
      showSelection(); // the handle's size depends on the drawing's scale
    };
    let remembered = false;
    try { remembered = localStorage.getItem("editor-big") === "1"; } catch { /* ignore */ }
    toggle.hidden = false;
    document.querySelector(".drag-hint")?.removeAttribute("hidden");
    setBig(remembered);
    toggle.addEventListener("click", () => setBig(!editor.classList.contains("big")));
  }

  // --- 7. Don't lose unsaved shapes --------------------------------------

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
