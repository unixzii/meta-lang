/* ============================================================================
   Meta Landing Page
   Real Checkout.meta source compiled via `metac` to JavaScript and Swift,
   with contiguous line-level and block-level correspondence mapping.
   ============================================================================ */

const BLOCKS = [
  {
    id: "cart",
    num: "01",
    metaTag: "01 DATA CLASS",
    metaDesc: "Immutable value type with Int32 cent fields",
    jsTag: "JS CLASS",
    jsDesc: "Frozen ES class with Int32 boundary checks",
    swiftTag: "SWIFT STRUCT",
    swiftDesc: "Native value-type struct with memberwise init",
  },
  {
    id: "coupon",
    num: "02",
    metaTag: "02 ENUM",
    metaDesc: "Tagged union with typed associated values",
    jsTag: "JS TAGGED OBJECT",
    jsDesc: "Frozen factory producing discriminated tag records",
    swiftTag: "SWIFT ENUM",
    swiftDesc: "Native Swift enum with associated Int32 payloads",
  },
  {
    id: "discount",
    num: "03",
    metaTag: "03 INTERNAL FUNC",
    metaDesc: "Module-private exhaustive switch over Coupon",
    jsTag: "JS DISPATCH",
    jsDesc: "Non-exported function matching tag branches with Int32 math",
    swiftTag: "SWIFT SWITCH",
    swiftDesc: "Internal Swift function with exhaustive pattern destructuring",
  },
  {
    id: "total",
    num: "04",
    metaTag: "04 EXPORT FUNC",
    metaDesc: "Public checkout rule with free shipping over $50",
    jsTag: "JS EXPORT",
    jsDesc: "Exported ES function coercing host input and wrapping Int32",
    swiftTag: "SWIFT PUBLIC",
    swiftDesc: "Public Swift function with wrapping arithmetic operators",
  },
];

// Each line has: { text, block, group }
// `group: null` (closing braces / structural wrappers) highlights the whole block cleanly
// so every line-level highlight is strictly contiguous with zero split-sandwich gaps.
const META_LINES = [
  { text: "export data class Cart {", block: "cart", group: "cart-head" },
  { text: "    let subtotalCents: Int32", block: "cart", group: "cart-sub" },
  { text: "    let shippingCents: Int32", block: "cart", group: "cart-ship" },
  { text: "}", block: "cart", group: null },

  { text: "export enum Coupon {", block: "coupon", group: "coupon-head" },
  { text: "    case none", block: "coupon", group: "coupon-none" },
  { text: "    case percentOff(Int32)", block: "coupon", group: "coupon-pct" },
  { text: "    case fixedOff(Int32)", block: "coupon", group: "coupon-fix" },
  { text: "}", block: "coupon", group: null },

  { text: "func discountFor(subtotal: Int32, coupon: Coupon) -> Int32 {", block: "discount", group: "disc-sig" },
  { text: "    switch coupon {", block: "discount", group: "disc-switch" },
  { text: "        case .none:", block: "discount", group: "disc-none" },
  { text: "            return 0", block: "discount", group: "disc-none" },
  { text: "        case .percentOff(rate):", block: "discount", group: "disc-pct" },
  { text: "            return subtotal * rate / 100", block: "discount", group: "disc-pct" },
  { text: "        case .fixedOff(amount):", block: "discount", group: "disc-fix" },
  { text: "            return amount", block: "discount", group: "disc-fix" },
  { text: "    }", block: "discount", group: null },
  { text: "}", block: "discount", group: null },

  { text: "export func finalTotal(cart: Cart, coupon: Coupon) -> Int32 {", block: "total", group: "tot-sig" },
  { text: "    let net = cart.subtotalCents - discountFor(cart.subtotalCents, coupon)", block: "total", group: "tot-net" },
  { text: "    if net <= 0 { return 0 }", block: "total", group: "tot-zero" },
  { text: "    if net >= 5000 { return net }", block: "total", group: "tot-free" },
  { text: "    return net + cart.shippingCents", block: "total", group: "tot-ship" },
  { text: "}", block: "total", group: null },
];

const JS_LINES = [
  { text: "export class Cart {", block: "cart", group: "cart-head" },
  { text: "  constructor(subtotalCents, shippingCents) {", block: "cart", group: "cart-head" },
  { text: "    this.subtotalCents = __metaInt32(subtotalCents);", block: "cart", group: "cart-sub" },
  { text: "    this.shippingCents = __metaInt32(shippingCents);", block: "cart", group: "cart-ship" },
  { text: "    Object.freeze(this);", block: "cart", group: null },
  { text: "  }", block: "cart", group: null },
  { text: "}", block: "cart", group: null },

  { text: "export const Coupon = Object.freeze({", block: "coupon", group: "coupon-head" },
  { text: '  ["none"]: Object.freeze({ tag: "none" }),', block: "coupon", group: "coupon-none" },
  { text: '  ["percentOff"](v) {', block: "coupon", group: "coupon-pct" },
  { text: '    return Object.freeze({ tag: "percentOff", value: __metaInt32(v) });', block: "coupon", group: "coupon-pct" },
  { text: "  },", block: "coupon", group: "coupon-pct" },
  { text: '  ["fixedOff"](v) {', block: "coupon", group: "coupon-fix" },
  { text: '    return Object.freeze({ tag: "fixedOff", value: __metaInt32(v) });', block: "coupon", group: "coupon-fix" },
  { text: "  }", block: "coupon", group: "coupon-fix" },
  { text: "});", block: "coupon", group: null },

  { text: "function discountFor(subtotal, coupon) {", block: "discount", group: "disc-sig" },
  { text: "  const __m = coupon;", block: "discount", group: "disc-switch" },
  { text: '  if (__m.tag === "none") { return 0; }', block: "discount", group: "disc-none" },
  { text: '  if (__m.tag === "percentOff") {', block: "discount", group: "disc-pct" },
  { text: "    const rate = __m.value;", block: "discount", group: "disc-pct" },
  { text: "    return ((__metaDiv(Math.imul(subtotal, rate), 100)) | 0);", block: "discount", group: "disc-pct" },
  { text: "  }", block: "discount", group: "disc-pct" },
  { text: '  if (__m.tag === "fixedOff") {', block: "discount", group: "disc-fix" },
  { text: "    const amount = __m.value;", block: "discount", group: "disc-fix" },
  { text: "    return amount;", block: "discount", group: "disc-fix" },
  { text: "  }", block: "discount", group: "disc-fix" },
  { text: "}", block: "discount", group: null },

  { text: "export function finalTotal(cart, coupon) {", block: "total", group: "tot-sig" },
  { text: "  cart = cart instanceof Cart", block: "total", group: "tot-sig" },
  { text: "    ? cart : new Cart(cart.subtotalCents, cart.shippingCents);", block: "total", group: "tot-sig" },
  { text: "  const net = (cart.subtotalCents - discountFor(cart.subtotalCents, coupon)) | 0;", block: "total", group: "tot-net" },
  { text: "  if ((net <= 0)) { return 0; }", block: "total", group: "tot-zero" },
  { text: "  if ((net >= 5000)) { return net; }", block: "total", group: "tot-free" },
  { text: "  return ((net + cart.shippingCents) | 0);", block: "total", group: "tot-ship" },
  { text: "}", block: "total", group: null },
];

const SWIFT_LINES = [
  { text: "public struct Cart {", block: "cart", group: "cart-head" },
  { text: "    public let subtotalCents: Int32", block: "cart", group: "cart-sub" },
  { text: "    public let shippingCents: Int32", block: "cart", group: "cart-ship" },
  { text: "    public init(subtotalCents: Int32, shippingCents: Int32) {", block: "cart", group: null },
  { text: "        self.subtotalCents = subtotalCents", block: "cart", group: null },
  { text: "        self.shippingCents = shippingCents", block: "cart", group: null },
  { text: "    }", block: "cart", group: null },
  { text: "}", block: "cart", group: null },

  { text: "public enum Coupon {", block: "coupon", group: "coupon-head" },
  { text: "    case none", block: "coupon", group: "coupon-none" },
  { text: "    case percentOff(Int32)", block: "coupon", group: "coupon-pct" },
  { text: "    case fixedOff(Int32)", block: "coupon", group: "coupon-fix" },
  { text: "}", block: "coupon", group: null },

  { text: "func discountFor(_ subtotal: Int32, _ coupon: Coupon) -> Int32 {", block: "discount", group: "disc-sig" },
  { text: "    switch coupon {", block: "discount", group: "disc-switch" },
  { text: "        case .none:", block: "discount", group: "disc-none" },
  { text: "            return Int32(0)", block: "discount", group: "disc-none" },
  { text: "        case .percentOff(let rate):", block: "discount", group: "disc-pct" },
  { text: "            return __metaDiv((subtotal &* rate), Int32(100))", block: "discount", group: "disc-pct" },
  { text: "        case .fixedOff(let amount):", block: "discount", group: "disc-fix" },
  { text: "            return amount", block: "discount", group: "disc-fix" },
  { text: "    }", block: "discount", group: null },
  { text: "}", block: "discount", group: null },

  { text: "public func finalTotal(_ cart: Cart, _ coupon: Coupon) -> Int32 {", block: "total", group: "tot-sig" },
  { text: "    let net: Int32 = (cart.subtotalCents &- discountFor(cart.subtotalCents, coupon))", block: "total", group: "tot-net" },
  { text: "    if (net <= Int32(0)) { return Int32(0) }", block: "total", group: "tot-zero" },
  { text: "    if (net >= Int32(5000)) { return net }", block: "total", group: "tot-free" },
  { text: "    return (net &+ cart.shippingCents)", block: "total", group: "tot-ship" },
  { text: "}", block: "total", group: null },
];

/* ----------------------------------------------------------------------------
   Monochrome Swiss Syntax Highlighter
   ---------------------------------------------------------------------------- */

const KEYWORDS = {
  meta: new Set(["export", "data", "class", "enum", "case", "func", "let", "var", "switch", "return", "if"]),
  js: new Set(["export", "class", "constructor", "this", "const", "let", "function", "if", "return", "new", "instanceof"]),
  swift: new Set(["public", "struct", "enum", "case", "func", "init", "let", "var", "self", "switch", "return", "if"]),
};

const TYPES = new Set(["Cart", "Coupon", "Int32", "Object", "Math"]);

function escapeHtml(str) {
  return str
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

function highlightLine(text, lang) {
  const kw = KEYWORDS[lang];
  const tokenRe = /("(?:[^"\\]|\\.)*")|(\b[A-Za-z_][A-Za-z0-9_]*\b)|(\b\d+\b)/g;
  let result = "";
  let lastIndex = 0;

  for (const match of text.matchAll(tokenRe)) {
    const idx = match.index;
    if (idx > lastIndex) {
      result += escapeHtml(text.slice(lastIndex, idx));
    }
    const [full, strTok, wordTok, numTok] = match;
    if (strTok) {
      result += `<span class="s-str">${escapeHtml(strTok)}</span>`;
    } else if (wordTok) {
      if (kw.has(wordTok)) {
        result += `<span class="s-kw">${escapeHtml(wordTok)}</span>`;
      } else if (TYPES.has(wordTok)) {
        result += `<span class="s-ty">${escapeHtml(wordTok)}</span>`;
      } else {
        result += escapeHtml(wordTok);
      }
    } else if (numTok) {
      result += `<span class="s-num">${escapeHtml(numTok)}</span>`;
    }
    lastIndex = idx + full.length;
  }

  if (lastIndex < text.length) {
    result += escapeHtml(text.slice(lastIndex));
  }
  return result;
}

/* ----------------------------------------------------------------------------
   Render Code Stages
   ---------------------------------------------------------------------------- */

function renderStage(container, lines, lang) {
  container.innerHTML = "";
  const sheet = document.createElement("div");
  sheet.className = "code-sheet";
  let lineNum = 1;

  for (const block of BLOCKS) {
    const blockLines = lines.filter((l) => l.block === block.id);
    const blockEl = document.createElement("div");
    blockEl.className = "code-block";
    blockEl.dataset.block = block.id;

    blockLines.forEach((line, idx) => {
      const row = document.createElement("div");
      row.className = "code-line";
      row.dataset.block = line.block;
      if (line.group) {
        row.dataset.group = line.group;
      }

      const numSpan = document.createElement("span");
      numSpan.className = "ln-num";
      numSpan.textContent = String(lineNum++).padStart(2, "0");

      const badgeSpan = document.createElement("span");
      badgeSpan.className = "ln-badge";
      badgeSpan.textContent = idx === 0 ? block.num : "";

      const codeSpan = document.createElement("span");
      codeSpan.className = "ln-code";
      codeSpan.innerHTML = highlightLine(line.text, lang);

      row.append(numSpan, badgeSpan, codeSpan);
      blockEl.appendChild(row);
    });

    sheet.appendChild(blockEl);
  }

  container.appendChild(sheet);
}

/* ----------------------------------------------------------------------------
   Sticky Split Showcase + Pixel-Aligned Seam SVG Bridge
   ---------------------------------------------------------------------------- */

function initCompareShowcase() {
  const runway = document.getElementById("compare");
  const grid = document.getElementById("compare-grid");
  const paneRight = document.getElementById("pane-right");
  const stageMeta = document.getElementById("stage-meta");
  const stageJs = document.getElementById("stage-js");
  const stageSwift = document.getElementById("stage-swift");
  const seamSvg = document.getElementById("seam-overlay");

  const btnJs = document.getElementById("btn-js");
  const btnSwift = document.getElementById("btn-swift");
  const rightFilename = document.getElementById("right-filename");

  const metaBlockTag = document.getElementById("meta-block-tag");
  const metaBlockDesc = document.getElementById("meta-block-desc");
  const targetBlockTag = document.getElementById("target-block-tag");
  const targetBlockDesc = document.getElementById("target-block-desc");

  if (!runway || !grid || !paneRight || !stageMeta || !stageJs || !stageSwift || !seamSvg) return;

  renderStage(stageMeta, META_LINES, "meta");
  renderStage(stageJs, JS_LINES, "js");
  renderStage(stageSwift, SWIFT_LINES, "swift");

  const state = {
    target: "js",
    scrollBlock: "cart",
    hoverBlock: null,
    hoverGroup: null,
    progress: 0,
  };

  const isMobile = () => window.matchMedia("(max-width: 820px)").matches;

  function activeRightStage() {
    return state.target === "swift" ? stageSwift : stageJs;
  }

  function applyHighlights() {
    const activeBlockId = state.hoverBlock || state.scrollBlock;
    const activeGroup = state.hoverGroup;
    const blockMeta = BLOCKS.find((b) => b.id === activeBlockId) || BLOCKS[0];

    const stages = [stageMeta, stageJs, stageSwift];
    for (const stage of stages) {
      stage.querySelectorAll(".code-block").forEach((el) => {
        el.classList.toggle("is-block-active", el.dataset.block === activeBlockId);
      });
      stage.querySelectorAll(".code-line").forEach((el) => {
        const matchLine = Boolean(activeGroup && el.dataset.group === activeGroup);
        el.classList.toggle("is-line-active", matchLine);
      });
    }

    metaBlockTag.textContent = blockMeta.metaTag;
    metaBlockDesc.textContent = blockMeta.metaDesc;

    if (state.target === "swift") {
      targetBlockTag.textContent = blockMeta.swiftTag;
      targetBlockDesc.textContent = blockMeta.swiftDesc;
    } else {
      targetBlockTag.textContent = blockMeta.jsTag;
      targetBlockDesc.textContent = blockMeta.jsDesc;
    }

    drawSeamBridge();
  }

  function getRangeRect(stage, selector) {
    const els = Array.from(stage.querySelectorAll(selector));
    if (els.length === 0) return null;
    const gridRect = grid.getBoundingClientRect();
    let top = Infinity;
    let bottom = -Infinity;
    let left = Infinity;
    let right = -Infinity;
    for (const el of els) {
      const r = el.getBoundingClientRect();
      top = Math.min(top, r.top - gridRect.top);
      bottom = Math.max(bottom, r.bottom - gridRect.top);
      left = Math.min(left, r.left - gridRect.left);
      right = Math.max(right, r.right - gridRect.left);
    }
    return { top, bottom, left, right, midY: (top + bottom) / 2 };
  }

  function drawSeamBridge() {
    if (isMobile()) {
      seamSvg.innerHTML = "";
      return;
    }

    const gridRect = grid.getBoundingClientRect();
    const w = gridRect.width;
    const h = gridRect.height;
    if (w <= 0 || h <= 0) return;

    seamSvg.setAttribute("viewBox", `0 0 ${w} ${h}`);
    seamSvg.innerHTML = "";

    // Exact pixel boundary where the black right pane begins
    const seamX = Math.round(paneRight.getBoundingClientRect().left - gridRect.left);
    const rightStage = activeRightStage();
    const activeBlockId = state.hoverBlock || state.scrollBlock;
    const activeGroup = state.hoverGroup;

    const selector = activeGroup
      ? `.code-line[data-group="${activeGroup}"]`
      : `.code-block[data-block="${activeBlockId}"]`;

    const leftRect = getRangeRect(stageMeta, selector);
    const rightRect = getRangeRect(rightStage, selector);
    if (!leftRect || !rightRect) return;

    const leftStageRect = stageMeta.getBoundingClientRect();
    const rightStageRect = rightStage.getBoundingClientRect();
    const leftClipRight = Math.round(leftStageRect.right - gridRect.left);
    const rightClipLeft = Math.round(rightStageRect.left - gridRect.left);
    const stageTop = Math.round(leftStageRect.top - gridRect.top);
    const stageBottom = Math.round(leftStageRect.bottom - gridRect.top);

    // Clamp to each pane's visible scroll viewport so horizontal scrolling
    // never lets a connector cross into the opposite pane or overlap code.
    const xL = Math.max(0, Math.min(Math.round(leftRect.right), leftClipRight, seamX));
    const xR = Math.min(w, Math.max(Math.round(rightRect.left), rightClipLeft, seamX));
    const yL = Math.round(Math.max(stageTop + 4, Math.min(stageBottom - 4, leftRect.midY))) + 0.5;
    const yR = Math.round(Math.max(stageTop + 4, Math.min(stageBottom - 4, rightRect.midY))) + 0.5;
    const rightGap = xR - seamX;
    const xTurn = rightGap >= 8 ? seamX + Math.round(rightGap / 2) + 0.5 : seamX + 0.5;

    const ns = "http://www.w3.org/2000/svg";

    // Left horizontal segment (pure black on white canvas, strictly <= seamX)
    if (xL < seamX) {
      const leftLine = document.createElementNS(ns, "line");
      leftLine.setAttribute("x1", String(xL));
      leftLine.setAttribute("y1", String(yL));
      leftLine.setAttribute("x2", String(seamX));
      leftLine.setAttribute("y2", String(yL));
      leftLine.setAttribute("stroke", "#0a0a0a");
      leftLine.setAttribute("stroke-width", "1");
      seamSvg.appendChild(leftLine);
    }

    // Right orthogonal route strictly inside the black pane (>= seamX)
    if (xR > seamX || Math.abs(yL - yR) > 0.5) {
      const rightPath = document.createElementNS(ns, "path");
      rightPath.setAttribute(
        "d",
        `M ${seamX + 0.5} ${yL} L ${xTurn} ${yL} L ${xTurn} ${yR} L ${Math.max(xR, seamX + 0.5)} ${yR}`
      );
      rightPath.setAttribute("fill", "none");
      rightPath.setAttribute("stroke", "#ffffff");
      rightPath.setAttribute("stroke-width", "1");
      seamSvg.appendChild(rightPath);
    }

    // Crisp registration tick right on the seam
    const seamNodeL = document.createElementNS(ns, "rect");
    seamNodeL.setAttribute("x", String(seamX - 3));
    seamNodeL.setAttribute("y", String(Math.round(yL) - 3));
    seamNodeL.setAttribute("width", "3");
    seamNodeL.setAttribute("height", "6");
    seamNodeL.setAttribute("fill", "#0a0a0a");
    seamSvg.appendChild(seamNodeL);

    const seamNodeR = document.createElementNS(ns, "rect");
    seamNodeR.setAttribute("x", String(seamX));
    seamNodeR.setAttribute("y", String(Math.round(yL) - 3));
    seamNodeR.setAttribute("width", "3");
    seamNodeR.setAttribute("height", "6");
    seamNodeR.setAttribute("fill", "#ffffff");
    seamSvg.appendChild(seamNodeR);
  }

  function setTargetUI(target) {
    state.target = target;
    const isSwift = target === "swift";
    btnJs.classList.toggle("is-active", !isSwift);
    btnJs.setAttribute("aria-selected", String(!isSwift));
    btnSwift.classList.toggle("is-active", isSwift);
    btnSwift.setAttribute("aria-selected", String(isSwift));
    rightFilename.textContent = isSwift ? "Checkout.swift" : "Checkout.mjs";

    stageJs.classList.toggle("is-mobile-shown", !isSwift);
    stageSwift.classList.toggle("is-mobile-shown", isSwift);
    stageSwift.classList.toggle("is-interactive", isSwift);
  }

  function updateFromScroll() {
    if (isMobile()) return;

    const rect = runway.getBoundingClientRect();
    const topOffset = 48;
    const scrollable = runway.offsetHeight - (window.innerHeight - topOffset);
    const raw = scrollable > 0 ? (topOffset - rect.top) / scrollable : 0;
    const progress = Math.max(0, Math.min(1, raw));
    state.progress = progress;

    const wipeStart = 0.44;
    const wipeEnd = 0.56;
    const wipeT = Math.max(0, Math.min(1, (progress - wipeStart) / (wipeEnd - wipeStart)));
    const insetTop = (1 - wipeT) * 100;
    stageSwift.style.clipPath = `inset(${insetTop.toFixed(2)}% 0 0 0)`;
    stageSwift.style.transform = `translateY(${((1 - wipeT) * 10).toFixed(2)}px)`;

    const nextTarget = progress >= 0.5 ? "swift" : "js";
    if (nextTarget !== state.target) {
      setTargetUI(nextTarget);
    }

    const localT = nextTarget === "js"
      ? Math.min(0.999, progress / 0.44)
      : Math.min(0.999, Math.max(0, (progress - 0.56) / 0.44));
    const blockIdx = Math.min(BLOCKS.length - 1, Math.floor(localT * BLOCKS.length));
    state.scrollBlock = BLOCKS[blockIdx].id;

    applyHighlights();
  }

  function bindStageEvents(stage) {
    stage.addEventListener("mouseover", (e) => {
      const line = e.target.closest(".code-line");
      if (!line) return;
      state.hoverBlock = line.dataset.block;
      state.hoverGroup = line.dataset.group || null;
      applyHighlights();
    });

    stage.addEventListener("mouseleave", () => {
      state.hoverBlock = null;
      state.hoverGroup = null;
      applyHighlights();
    });

    stage.addEventListener("scroll", () => {
      drawSeamBridge();
    });
  }

  bindStageEvents(stageMeta);
  bindStageEvents(stageJs);
  bindStageEvents(stageSwift);

  function jumpToTarget(target) {
    if (isMobile()) {
      setTargetUI(target);
      applyHighlights();
      return;
    }
    const topOffset = 48;
    const runwayTop = runway.getBoundingClientRect().top + window.scrollY - topOffset;
    const scrollable = runway.offsetHeight - (window.innerHeight - topOffset);
    const targetProgress = target === "swift" ? 0.64 : 0.08;
    window.scrollTo({
      top: runwayTop + scrollable * targetProgress,
      behavior: "smooth",
    });
  }

  btnJs.addEventListener("click", () => jumpToTarget("js"));
  btnSwift.addEventListener("click", () => jumpToTarget("swift"));

  let ticking = false;
  window.addEventListener(
    "scroll",
    () => {
      if (!ticking) {
        ticking = true;
        requestAnimationFrame(() => {
          updateFromScroll();
          ticking = false;
        });
      }
    },
    { passive: true }
  );

  window.addEventListener("resize", () => {
    if (isMobile()) {
      setTargetUI(state.target);
      applyHighlights();
    } else {
      updateFromScroll();
    }
  });

  setTargetUI("js");
  if (isMobile()) {
    applyHighlights();
  } else {
    updateFromScroll();
  }
}

/* ----------------------------------------------------------------------------
   Copy CLI Snippet
   ---------------------------------------------------------------------------- */

function initCopyCli() {
  const btn = document.getElementById("copy-cli");
  const label = document.getElementById("copy-label");
  const icon = document.getElementById("copy-icon");
  const code = document.getElementById("cli-code");
  if (!btn || !label || !icon || !code) return;

  const COPY_SVG = `<rect width="14" height="14" x="8" y="8" /><path d="M4 16H2V2h14v2" />`;
  const CHECK_SVG = `<path d="M20 6 9 17l-5-5" />`;

  btn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(code.textContent.trim());
      label.textContent = "COPIED";
      icon.innerHTML = CHECK_SVG;
      setTimeout(() => {
        label.textContent = "COPY";
        icon.innerHTML = COPY_SVG;
      }, 1500);
    } catch {
      label.textContent = "ERROR";
      setTimeout(() => {
        label.textContent = "COPY";
      }, 1500);
    }
  });
}

/* ----------------------------------------------------------------------------
   Boot
   ---------------------------------------------------------------------------- */

initCompareShowcase();
initCopyCli();
