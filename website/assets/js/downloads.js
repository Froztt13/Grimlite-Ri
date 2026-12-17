/* Grimlite Ri — Download Bots page (renders static catalog from assets/data/bots-data.js) */
(function () {
  "use strict";

  const data = window.GRIMLITE_BOTS;
  const root = document.getElementById("bots-root");
  if (!data || !root) return;

  const $ = (sel) => document.querySelector(sel);
  const state = {
    query: "",
    type: "all",
    category: "all",
    sort: "category",
    view: "grid",
  };

  const TYPE_LABEL = { gbot: "GBOT", json: "JSON", txt: "TXT" };
  const TYPE_TITLE = {
    gbot: "Script .gbot — can be loaded directly in Grimlite Ri / Grimlite-Li",
    json: "JSON config (Maid Remake or other configs)",
    txt: "Supporting text file",
  };

  function esc(s) {
    return String(s ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function fileIcon(type) {
    const label = TYPE_LABEL[type] || esc(type).toUpperCase().slice(0, 6);
    return `<div class="file-icon ${esc(type)}" title="${esc(TYPE_TITLE[type] || type)}">${esc(label)}</div>`;
  }

  function setStats() {
    const t = data.totals;
    const sf = $("#stat-files");
    const sg = $("#stat-gbot");
    const sc = $("#stat-cats");
    const sz = $("#stat-zip");
    if (sf) sf.textContent = t.files;
    if (sg) sg.textContent = t.gbot;
    if (sc) sc.textContent = t.categories;
    if (sz) sz.textContent = t.allZipSize;
    const all = $("#download-all");
    if (all && data.allZip) all.setAttribute("href", data.allZip);
  }

  function renderChips() {
    const host = $("#category-chips");
    if (!host) return;
    const chips = [
      `<button class="chip ${state.category === "all" ? "active" : ""}" data-cat="all" role="tab">All <span class="cnt">${data.totals.files}</span></button>`,
    ];
    data.categories.forEach((cat) => {
      chips.push(
        `<button class="chip ${state.category === cat.id ? "active" : ""}" data-cat="${esc(cat.id)}" role="tab">${esc(cat.title)} <span class="cnt">${cat.count}</span></button>`
      );
    });
    host.innerHTML = chips.join("");
  }

  function filterFiles(cat) {
    const q = state.query.trim().toLowerCase();
    let files = cat.files.filter((f) => {
      if (state.type !== "all" && f.type !== state.type) return false;
      if (!q) return true;
      const hay = `${f.name} ${f.rel} ${f.description} ${f.author} ${cat.title} ${f.type}`.toLowerCase();
      return hay.includes(q);
    });
    if (state.sort === "name-asc") files = files.slice().sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
    if (state.sort === "name-desc") files = files.slice().sort((a, b) => b.name.localeCompare(a.name, undefined, { numeric: true }));
    if (state.sort === "size-desc") files = files.slice().sort((a, b) => b.size - a.size);
    return files;
  }

  function fileCard(file, idx) {
    const metaBits = [];
    if (file.author && file.author.toLowerCase() !== "author") metaBits.push(`<span>by ${esc(file.author)}</span>`);
    if (typeof file.commands === "number") metaBits.push(`<span>${file.commands} commands</span>`);
    metaBits.push(`<span>${esc(file.sizeLabel)}</span>`);
    const desc = file.description ? `<div class="bot-desc" title="${esc(file.description)}">${esc(file.description)}</div>` : "";
    return `
      <article class="bot-card" data-file="${esc(file.rel)}" style="--d:${Math.min(idx, 14) * 28}ms">
        ${fileIcon(file.type)}
        <div class="bot-info">
          <div class="bot-name" title="${esc(file.rel)}">${esc(file.name)}</div>
          <div class="bot-meta">${metaBits.join('<span class="sep">•</span>')}</div>
          ${desc}
        </div>
        <div class="bot-actions">
          <a class="btn btn-primary" href="${esc(file.href)}" download="${esc(file.name)}" title="Download this file">Download</a>
          <button class="btn btn-outline btn-icon copy-link" data-href="${esc(file.href)}" title="Copy download link" aria-label="Copy download link">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg>
          </button>
        </div>
      </article>`;
  }

  function render() {
    const cats = data.categories.filter((c) => state.category === "all" || c.id === state.category);
    const blocks = [];
    let totalShown = 0;

    cats.forEach((cat) => {
      const files = filterFiles(cat);
      if (!files.length) return;
      totalShown += files.length;
      blocks.push(`
        <section class="bot-category" id="cat-${esc(cat.id.toLowerCase().replace(/[^a-z0-9]+/g, "-"))}">
          <header class="cat-head">
            <div class="cat-title-wrap">
              <div class="cat-icon">${esc(cat.icon)}</div>
              <div>
                <h2>${esc(cat.title)} <span class="badge badge-neutral">${esc(cat.badge)}</span> <span class="badge badge-success">${files.length} file</span></h2>
                <p>${esc(cat.description)}</p>
              </div>
            </div>
            <div class="cat-actions">
              <span class="cat-zip-meta">ZIP ${esc(cat.zipSize)}</span>
              <a class="btn btn-outline btn-sm" href="${esc(cat.zip)}" download title="Download all ${esc(cat.title)} files as ZIP">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
                ZIP
              </a>
            </div>
          </header>
          <div class="bot-grid ${state.view === "list" ? "list-view" : ""}">
            ${files.map((f, i) => fileCard(f, i)).join("")}
          </div>
        </section>`);
    });

    if (!blocks.length) {
      blocks.push(`
        <div class="empty-state">
          <div class="es-icon">🔎</div>
          <h3>No matching bots</h3>
          <p>Try a different keyword or reset the filters.</p>
          <button class="btn btn-primary" id="reset-filters">Reset filters</button>
        </div>`);
    } else {
      blocks.unshift(`
        <div class="callout callout-info" style="margin:0 0 20px;animation:fadeIn .3s ease both">
          <div class="ic">📦</div>
          <div>Showing <strong>${totalShown}</strong> file${totalShown === 1 ? "" : "s"}${state.query ? ` for “${esc(state.query)}”` : ""}. Click <strong>Download</strong> on a file card for a single file, or the <strong>ZIP</strong> button per category. Everything is also available in the <a href="${esc(data.allZip)}" download>full ZIP (${esc(data.totals.allZipSize)})</a>.</div>
        </div>`);
    }

    root.innerHTML = blocks.join("");
    bindCardEvents();
  }

  function bindCardEvents() {
    const reset = $("#reset-filters");
    if (reset) {
      reset.addEventListener("click", () => {
        state.query = "";
        state.type = "all";
        state.category = "all";
        state.sort = "category";
        const search = $("#bot-search");
        if (search) search.value = "";
        const typeSel = $("#type-filter");
        if (typeSel) typeSel.value = "all";
        const sortSel = $("#sort-by");
        if (sortSel) sortSel.value = "category";
        renderChips();
        render();
      });
    }
    root.querySelectorAll(".copy-link").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const href = btn.getAttribute("data-href");
        const abs = new URL(href, location.href).href;
        try {
          await navigator.clipboard.writeText(abs);
          if (window.grimliteToast) window.grimliteToast("Download link copied");
        } catch (_) {
          if (window.grimliteToast) window.grimliteToast("Failed to copy link");
        }
      });
    });
  }

  function bindControls() {
    const search = $("#bot-search");
    const typeSel = $("#type-filter");
    const sortSel = $("#sort-by");
    const chips = $("#category-chips");

    let t = 0;
    if (search) {
      search.addEventListener("input", () => {
        clearTimeout(t);
        t = setTimeout(() => {
          state.query = search.value;
          render();
        }, 120);
      });
    }
    if (typeSel) {
      typeSel.addEventListener("change", () => {
        state.type = typeSel.value;
        render();
      });
    }
    if (sortSel) {
      sortSel.addEventListener("change", () => {
        state.sort = sortSel.value;
        render();
      });
    }
    if (chips) {
      chips.addEventListener("click", (e) => {
        const chip = e.target.closest(".chip");
        if (!chip) return;
        state.category = chip.getAttribute("data-cat") || "all";
        renderChips();
        render();
      });
    }
    const btnGrid = $("#view-grid");
    const btnList = $("#view-list");
    const setView = (v) => {
      state.view = v;
      if (btnGrid) btnGrid.classList.toggle("active", v === "grid");
      if (btnList) btnList.classList.toggle("active", v === "list");
      try {
        localStorage.setItem("grimlite-bots-view", v);
      } catch (_) {}
      render();
    };
    if (btnGrid) btnGrid.addEventListener("click", () => setView("grid"));
    if (btnList) btnList.addEventListener("click", () => setView("list"));
    try {
      const saved = localStorage.getItem("grimlite-bots-view");
      if (saved === "list") {
        state.view = "list";
        if (btnGrid) btnGrid.classList.remove("active");
        if (btnList) btnList.classList.add("active");
      }
    } catch (_) {}

    // Deep-link: downloads.html#cat-loo or #bot-...
    const hash = decodeURIComponent(location.hash || "").slice(1);
    if (hash.startsWith("cat-")) {
      const found = data.categories.find(
        (c) => `cat-${c.id.toLowerCase().replace(/[^a-z0-9]+/g, "-")}` === hash
      );
      if (found) state.category = found.id;
    } else if (hash.startsWith("q=")) {
      state.query = hash.slice(2);
      if (search) search.value = state.query;
    }
  }

  setStats();
  bindControls();
  renderChips();
  render();
})();
