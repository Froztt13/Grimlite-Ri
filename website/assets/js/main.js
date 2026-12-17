/* Grimlite Ri — shared site interactions (navigation, reveal, progress, copy, tabs, toast) */
(function () {
  "use strict";

  const $ = (sel, root) => (root || document).querySelector(sel);
  const $$ = (sel, root) => Array.from((root || document).querySelectorAll(sel));

  const prefersReduced = () =>
    window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /* ---------- Toast ---------- */
  function toast(message) {
    let host = $("#toast");
    if (!host) {
      host = document.createElement("div");
      host.id = "toast";
      document.body.appendChild(host);
    }
    const el = document.createElement("div");
    el.className = "toast-msg";
    el.textContent = message;
    host.appendChild(el);
    setTimeout(() => {
      el.style.transition = "opacity .3s ease, transform .3s ease";
      el.style.opacity = "0";
      el.style.transform = "translateY(8px)";
      setTimeout(() => el.remove(), 320);
    }, 2200);
  }
  window.grimliteToast = toast;

  /* ---------- Navigating / header / progress / back-to-top ---------- */
  function initChrome() {
    const header = $(".site-header");
    const progress = $("#reading-progress");
    const toTop = $("#to-top");

    const onScroll = () => {
      const y = window.scrollY || document.documentElement.scrollTop;
      if (header) header.classList.toggle("scrolled", y > 12);
      if (progress) {
        const max = document.documentElement.scrollHeight - window.innerHeight;
        const pct = max > 0 ? Math.min(100, Math.max(0, (y / max) * 100)) : 0;
        progress.style.width = pct.toFixed(2) + "%";
      }
      if (toTop) toTop.classList.toggle("show", y > 480);
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    onScroll();

    if (toTop) {
      toTop.addEventListener("click", () => {
        window.scrollTo({ top: 0, behavior: prefersReduced() ? "auto" : "smooth" });
      });
    }

    // Mobile nav toggle
    const toggle = $(".nav-toggle");
    const links = $(".nav-links");
    if (toggle && links) {
      toggle.addEventListener("click", () => {
        const open = links.classList.toggle("open");
        toggle.classList.toggle("open", open);
        toggle.setAttribute("aria-expanded", open ? "true" : "false");
      });
      $$("a", links).forEach((a) =>
        a.addEventListener("click", () => {
          links.classList.remove("open");
          toggle.classList.remove("open");
          toggle.setAttribute("aria-expanded", "false");
        })
      );
    }

    // Mark active nav link based on current file
    const path = location.pathname.split("/").pop() || "index.html";
    $$(".nav-links a").forEach((a) => {
      const href = (a.getAttribute("href") || "").split("#")[0];
      if (href === path || (path === "" && href === "index.html")) {
        a.classList.add("active");
      }
    });
  }

  /* ---------- Reveal on scroll ---------- */
  function initReveal() {
    const items = $$(".reveal");
    if (!items.length) return;
    if (prefersReduced() || !("IntersectionObserver" in window)) {
      items.forEach((it) => it.classList.add("is-visible"));
      return;
    }
    document.documentElement.classList.add("reveal-ready");
    // Stagger children inside grids when not explicitly set
    $$("[data-stagger]").forEach((parent) => {
      Array.from(parent.children).forEach((child, i) => {
        child.classList.add("reveal");
        if (!child.style.getPropertyValue("--reveal-delay")) {
          child.style.setProperty("--reveal-delay", `${Math.min(i, 9) * 60}ms`);
        }
      });
    });
    const io = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-visible");
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.08, rootMargin: "0px 0px -40px 0px" }
    );
    $$(".reveal").forEach((el) => io.observe(el));
  }

  /* ---------- Feature card pointer glow ---------- */
  function initCardGlow() {
    $$(".feature-card").forEach((card) => {
      card.addEventListener("pointermove", (e) => {
        const r = card.getBoundingClientRect();
        card.style.setProperty("--mx", `${e.clientX - r.left}px`);
        card.style.setProperty("--my", `${e.clientY - r.top}px`);
      });
    });
  }

  /* ---------- Count-up numbers ---------- */
  function initCounters() {
    const els = $$("[data-count]");
    if (!els.length) return;
    const animate = (el) => {
      const target = parseFloat(el.dataset.count || "0");
      const suffix = el.dataset.suffix || "";
      const decimals = parseInt(el.dataset.decimals || "0", 10);
      if (prefersReduced() || !("requestAnimationFrame" in window)) {
        el.textContent = target.toFixed(decimals) + suffix;
        return;
      }
      const duration = 1200;
      const start = performance.now();
      const step = (now) => {
        const t = Math.min(1, (now - start) / duration);
        const eased = 1 - Math.pow(1 - t, 3);
        el.textContent = (target * eased).toFixed(decimals) + suffix;
        if (t < 1) requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
    };
    if (!("IntersectionObserver" in window)) {
      els.forEach(animate);
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            animate(entry.target);
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.4 }
    );
    els.forEach((el) => io.observe(el));
  }

  /* ---------- Copy buttons ---------- */
  async function copyText(text) {
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(text);
        return true;
      }
    } catch (_) {
      /* fall through */
    }
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      ta.remove();
      return ok;
    } catch (_) {
      return false;
    }
  }

  function initCopyButtons() {
    document.addEventListener("click", async (e) => {
      const btn = e.target.closest("[data-copy]");
      if (!btn) return;
      const sel = btn.getAttribute("data-copy");
      const source = sel ? $(sel) : btn.closest(".code-block")?.querySelector("pre");
      if (!source) return;
      const text = source.innerText || source.textContent || "";
      const ok = await copyText(text);
      const label = btn.querySelector(".copy-label");
      const prev = label ? label.textContent : btn.textContent;
      if (label) label.textContent = ok ? "Copied!" : "Failed";
      else btn.textContent = ok ? "Copied!" : "Failed";
      btn.classList.toggle("copied", ok);
      toast(ok ? "Copied to clipboard" : "Copy failed — select manually");
      setTimeout(() => {
        if (label) label.textContent = prev;
        else btn.textContent = prev;
        btn.classList.remove("copied");
      }, 1600);
    });
  }

  /* ---------- Tabs ---------- */
  function initTabs() {
    $$(".tabs").forEach((tabs) => {
      const buttons = $$(".tab-btn", tabs);
      const panels = $$(".tab-panel", tabs);
      buttons.forEach((btn, idx) => {
        btn.addEventListener("click", () => {
          buttons.forEach((b) => b.classList.toggle("active", b === btn));
          panels.forEach((p, pi) => p.classList.toggle("active", pi === idx));
        });
      });
    });
  }

  /* ---------- Accordions ---------- */
  function initAccordions() {
    $$(".accordion").forEach((acc) => {
      $$(".acc-head", acc).forEach((head) => {
        head.addEventListener("click", () => {
          const item = head.closest(".acc-item");
          const parent = head.closest(".accordion");
          const isOpen = item.classList.contains("open");
          if (parent.hasAttribute("data-single")) {
            $$(".acc-item", parent).forEach((it) => it.classList.remove("open"));
          }
          if (!isOpen) item.classList.add("open");
        });
      });
    });
  }

  /* ---------- Docs sidebar active highlight ---------- */
  function initDocsSidebar() {
    const links = $$(".docs-sidebar a[href^='#']");
    if (!links.length) return;
    const sections = links
      .map((a) => document.getElementById(a.getAttribute("href").slice(1)))
      .filter(Boolean);
    if (!sections.length) return;
    const setActive = (id) => {
      links.forEach((a) => a.classList.toggle("active", a.getAttribute("href") === `#${id}`));
    };
    const io = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((e) => e.isIntersecting)
          .sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
        if (visible.length) setActive(visible[0].target.id);
      },
      { rootMargin: "-96px 0px -68% 0px", threshold: [0, 0.1] }
    );
    sections.forEach((s) => io.observe(s));
    setActive(sections[0].id);
  }

  /* ---------- Hero app mock animated log ---------- */
  function initHeroMock() {
    const log = $("#mock-log");
    if (!log) return;
    const lines = [
      { cls: "crim", text: "[Bot] Loaded .gbot — Lord of Order #3" },
      { cls: "info", text: "[Bot] Join map: dreadrock-a · cell r2" },
      { cls: "txt", text: "[Combat] Target → Vath · KillFor Ice Katana" },
      { cls: "crim", text: "[SmartCombat] Chrono ShadowSlayer: Rift 4/4 → Skill 4" },
      { cls: "ok", text: "[Quest] Accept-first priority: quest 7156 accepted" },
      { cls: "info", text: "[Maid] Following leader · .tp sync" },
      { cls: "ok", text: "[Drop] Bank transfer completed" },
      { cls: "warn", text: "[AntiCounter] Counter Attack detected → pause" },
      { cls: "ok", text: "[Maid] Safe Skill: HP ≤ 60% → Heal" },
      { cls: "crim", text: "[Bot] Loop restart · Farm complete" },
    ];
    const skills = $$(".mock-skill");
    let i = 0;
    const render = () => {
      const now = new Date();
      const ts = now.toTimeString().slice(0, 8);
      const item = lines[i % lines.length];
      const row = document.createElement("div");
      row.className = "ln show";
      row.innerHTML = `<span class="ts">${ts}</span><span class="${item.cls}">${item.text}</span>`;
      log.appendChild(row);
      while (log.children.length > 7) log.removeChild(log.firstChild);
      // Animate one skill slot like a combo firing
      if (skills.length) {
        skills.forEach((s) => s.classList.remove("lit"));
        const s = skills[i % skills.length];
        s.classList.add("lit");
        setTimeout(() => s.classList.remove("lit"), 1300);
      }
      i += 1;
    };
    render();
    if (prefersReduced()) return;
    setInterval(render, 1500);
  }

  /* ---------- Hero particles canvas ---------- */
  function initHeroParticles() {
    const canvas = $("#hero-particles");
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    let w = 0;
    let h = 0;
    let dpr = Math.min(window.devicePixelRatio || 1, 2);
    let particles = [];
    let rafId = 0;
    let running = true;

    const resize = () => {
      const rect = canvas.parentElement.getBoundingClientRect();
      w = rect.width;
      h = rect.height;
      canvas.width = Math.floor(w * dpr);
      canvas.height = Math.floor(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const count = Math.min(70, Math.max(22, Math.floor((w * h) / 17000)));
      particles = Array.from({ length: count }, () => ({
        x: Math.random() * w,
        y: Math.random() * h,
        r: 0.8 + Math.random() * 1.9,
        vx: (Math.random() - 0.5) * 0.22,
        vy: -0.12 - Math.random() * 0.32,
        alpha: 0.16 + Math.random() * 0.4,
        hue: Math.random() < 0.75 ? "230,57,70" : "255,138,149",
      }));
    };

    const frame = () => {
      if (!running) return;
      ctx.clearRect(0, 0, w, h);
      for (const p of particles) {
        p.x += p.vx;
        p.y += p.vy;
        if (p.y < -10) {
          p.y = h + 10;
          p.x = Math.random() * w;
        }
        if (p.x < -10) p.x = w + 10;
        if (p.x > w + 10) p.x = -10;
        ctx.beginPath();
        ctx.fillStyle = `rgba(${p.hue},${p.alpha})`;
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fill();
      }
      rafId = requestAnimationFrame(frame);
    };

    resize();
    window.addEventListener("resize", () => {
      clearTimeout(canvas._t);
      canvas._t = setTimeout(resize, 120);
    });
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) {
        running = false;
        cancelAnimationFrame(rafId);
      } else if (!prefersReduced()) {
        running = true;
        rafId = requestAnimationFrame(frame);
      }
    });
    if (!prefersReduced()) rafId = requestAnimationFrame(frame);
  }

  /* ---------- Smart Combat animated demos (Chrono ShadowSlayer + TimeKeeper) ---------- */
  function initComboDemo() {
    const demos = Array.from(document.querySelectorAll(".combo-demo"));
    if (!demos.length) return;
    const reduce = prefersReduced();

    const restart = (el, cls) => {
      if (!el) return;
      el.classList.remove(cls);
      // force reflow so the CSS animation replays on every click
      void el.offsetWidth;
      el.classList.add(cls);
    };

    const setupDemo = (demo) => {
      const mode = demo.dataset.mode || "chrono";
      const rows = Array.from(demo.querySelectorAll(".rule-row"));
      const skills = Array.from(demo.querySelectorAll(".lane-skill"));
      const status = demo.querySelector(".combo-status");
      const meter = demo.querySelector(".counter-meter");
      const pips = Array.from(demo.querySelectorAll(".cm-pips i"));
      const cmValue = demo.querySelector(".cm-value");
      const skill4 = demo.querySelector('[data-skill="4"]');
      const countBadge = skill4 && skill4.querySelector(".lane-count");
      const compressPill = demo.querySelector('[data-aura="compress"]');
      const nukePill = demo.querySelector('[data-aura="nuke"]');
      const cmLabelCode = demo.querySelector(".cm-label code");

      // A step describes one engine decision:
      // skill = 1..6 to highlight (0 = no cast, e.g. blocked),
      // row = rule row index to pulse (null = none),
      // counter = 0..4 pips filled, run = cast badge count on Skill 4,
      // blocked = true to show a rejected click on Skill 4,
      // aura = { compress: "active"|"inactive", nuke: "locked"|"unlocked" }
      const chronoSteps = [
        { row: 1, skill: 2, counter: 0, run: 0, text: "Rounds Empty > 0  →  Skill 2 (Reload)" },
        { row: 2, skill: 3, counter: 0, run: 0, text: "Temporal Rift < 1  →  Skill 3 (Open Rift)" },
        { row: 3, skill: 4, counter: 1, run: 1, text: "No conditions  →  Skill 4  ·  counter rift = 1" },
        { row: 3, skill: 4, counter: 2, run: 2, text: "No conditions  →  Skill 4  ·  counter rift = 2" },
        { row: 3, skill: 4, counter: 3, run: 3, text: "No conditions  →  Skill 4  ·  counter rift = 3" },
        { row: 3, skill: 4, counter: 4, run: 4, text: "No conditions  →  Skill 4  ·  counter rift = 4" },
        { row: 0, skill: 5, counter: 0, run: 0, nuke: true, text: "Counter rift ≥ 4  →  Skill 5 (Nuke)  ·  Set rift = 0" },
      ];

      // TimeKeeper: Skill 1 is the auto-attack (always red / always on, never animated).
      // Skill 2 and Skill 5 each add +1 Temporal Rift stack; Skill 3 applies Compress Time
      // (10 s, no rift stack); Skill 4 spends all 4 stacks, resets Temporal Rift to 0 and nukes.
      // Compress Time > 0 => Skill 3 is guarded (skipped, no click). Temporal Rift < 4 =>
      // Skill 4 is guarded (skipped, no click). A guarded skill is never clicked: the rotation
      // simply moves on to the next available skill.
      const timekeeperSteps = [
        { row: 0, skill: 3, rift: 0, run: 0, timer: 10, skip: [4], aura: { compress: "active", nuke: "locked" }, text: "Compress Time <= 0  →  override: Skill 3  ·  buff applied (10 s), no rift stack" },
        { row: 1, skill: 2, rift: 1, run: 0, timer: 8, skip: [3, 4], aura: { compress: "active", nuke: "locked" }, text: "Skill 3 & 4 guarded → skip to Skill 2  ·  +1 Temporal Rift (1 / 4)" },
        { row: 1, skill: 5, rift: 2, run: 0, timer: 7, skip: [3, 4], aura: { compress: "active", nuke: "locked" }, text: "Skill 3 & 4 guarded → skip to Skill 5  ·  +1 Temporal Rift (2 / 4)" },
        { row: 1, skill: 2, rift: 3, run: 0, timer: 5, skip: [3, 4], aura: { compress: "active", nuke: "locked" }, text: "Rotate → Skill 2  ·  +1 Temporal Rift (3 / 4)" },
        { row: 1, skill: 5, rift: 4, run: 0, timer: 4, skip: [3], aura: { compress: "active", nuke: "unlocked" }, text: "Skill 3 guarded → Skill 5  ·  Temporal Rift reaches 4 / 4, Skill 4 unlocked" },
        { row: 1, skill: 4, rift: 0, run: 1, nuke: true, timer: 3, skip: [3], aura: { compress: "active", nuke: "locked" }, text: "Temporal Rift = 4  →  Skill 4 (Nuke) fires  ·  rift reset to 0" },
        { row: 0, skill: 3, rift: 0, run: 0, timer: 10, skip: [4], aura: { compress: "active", nuke: "locked" }, text: "Compress Time expired (0 s)  →  override: Skill 3 recast (10 s)" },
      ];

      const isTimekeeper = mode === "timekeeper";
      const steps = isTimekeeper ? timekeeperSteps : chronoSteps;
      const intervalMs = isTimekeeper ? 1100 : 1150;

      let idx = 0;
      let timer = 0;

      const render = () => {
        const step = steps[idx % steps.length];

        rows.forEach((r, ri) => r.classList.toggle("fired", ri === step.row));

        skills.forEach((s, si) => {
          const num = si + 1;
          if (isTimekeeper) {
            // Skill 1 is the auto-attack: always red, never clicked/animated
            if (num === 1) {
              s.classList.remove("hot", "skipped");
              return;
            }
            const isSkipped = step.skip.includes(num);
            const hot = num === step.skill && !isSkipped;
            s.classList.toggle("skipped", isSkipped);
            s.classList.toggle("hot", hot);
            if (num === 4) s.classList.toggle("locked-skill", step.aura.nuke !== "unlocked");
            if (hot) restart(s, "hot");
            return;
          }
          const hot = num === step.skill;
          s.classList.toggle("hot", hot);
          if (hot) restart(s, "hot");
        });

        if (skill4) {
          skill4.classList.toggle("stacked", !isTimekeeper && step.run > 0);
          if (countBadge) {
            if (!isTimekeeper && step.run > 0) {
              countBadge.textContent = `×${step.run}`;
              countBadge.classList.add("show");
              restart(countBadge, "show");
            } else {
              countBadge.classList.remove("show");
              countBadge.textContent = "";
            }
          }
        }

        if (isTimekeeper) {
          // TimeKeeper meter shows Temporal Rift aura stacks (0..4)
          const rift = step.rift;
          pips.forEach((p, pi) => {
            const on = pi < rift;
            p.classList.toggle("on", on);
            p.classList.remove("pop");
            if (on && pi === rift - 1) restart(p, "pop");
          });
          if (cmValue) cmValue.textContent = `${rift} / 4`;
          if (cmLabelCode) cmLabelCode.textContent = "Temporal Rift";
          if (meter) {
            meter.classList.toggle("nuke", !!step.nuke);
            if (step.nuke) restart(meter, "nuke");
          }
          if (compressPill) {
            const active = step.aura.compress === "active";
            compressPill.classList.toggle("active", active);
            compressPill.classList.remove("inactive");
            if (!active) restart(compressPill, "inactive");
            compressPill.classList.toggle("expiring", active && step.timer <= 3);
            const val = compressPill.querySelector(".aura-val");
            if (val) val.textContent = active ? `active · ${step.timer}s` : "missing · 0s";
          }
          if (nukePill) {
            const unlocked = step.aura.nuke === "unlocked";
            nukePill.classList.toggle("unlocked", unlocked);
            nukePill.classList.toggle("locked", !unlocked);
            const val = nukePill.querySelector(".aura-val");
            if (val) val.textContent = unlocked ? "unlocked · rift ≥ 4" : "locked · rift < 4";
          }
        } else {
          const counter = step.counter || 0;
          pips.forEach((p, pi) => {
            const on = pi < counter;
            const wasOn = p.classList.contains("on");
            p.classList.toggle("on", on);
            if (on && pi === counter - 1) restart(p, "pop");
            if (!on && wasOn) p.classList.remove("pop");
          });
          if (cmValue) cmValue.textContent = `${counter} / 4`;
          if (meter) {
            meter.classList.toggle("nuke", !!step.nuke);
            if (step.nuke) restart(meter, "nuke");
          }
        }

        if (status) status.textContent = `▶ ${step.text}`;
        demo.dataset.state = step.nuke
          ? "nuke"
          : step.skill
            ? "cast"
            : "idle";
        idx += 1;
      };

      const start = () => {
        if (reduce || timer) return;
        timer = setInterval(render, intervalMs);
      };
      const stop = () => {
        if (timer) {
          clearInterval(timer);
          timer = 0;
        }
      };

      render();
      start();

      if ("IntersectionObserver" in window) {
        const io = new IntersectionObserver(
          (entries) => {
            entries.forEach((entry) => (entry.isIntersecting ? start() : stop()));
          },
          { threshold: 0.15 }
        );
        io.observe(demo);
      }
      document.addEventListener("visibilitychange", () => {
        if (document.hidden) stop();
        else start();
      });
      demo.addEventListener("click", () => {
        idx = 0;
        render();
      });
    };

    demos.forEach(setupDemo);
  }

  /* ---------- Boot ---------- */
  function boot() {
    initChrome();
    initHeroMock();
    initHeroParticles();
    initComboDemo();
    initTabs();
    initAccordions();
    initCopyButtons();
    initCardGlow();
    initCounters();
    initReveal();
    initDocsSidebar();
    document.dispatchEvent(new CustomEvent("grimlite:ready"));
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
