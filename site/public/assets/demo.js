// The hero's working replica of the launcher: the same calculator rules and
// the same ranking idea (exact > prefix > substring > in-order letters) as the app.
(() => {
  "use strict";

  const APPS = [
    ["Safari", "Safari", "#1a8cff"],
    ["Mail", "メール", "#2f7bf5"],
    ["Calendar", "カレンダー", "#f2464b"],
    ["Notes", "メモ", "#e6b800"],
    ["Music", "ミュージック", "#fa3c5a"],
    ["System Settings", "システム設定", "#7b7b8f"],
    ["Terminal", "ターミナル", "#2b2b38"],
    ["Finder", "Finder", "#2d9cff"],
    ["Xcode", "Xcode", "#1c7cf2"],
    ["Photos", "写真", "#f08a24"],
    ["Maps", "マップ", "#2fb24c"],
    ["Preview", "プレビュー", "#4f8de8"],
    ["Visual Studio Code", "Visual Studio Code", "#2489ca"],
    ["Keynote", "Keynote", "#3d7cf0"],
    ["Numbers", "Numbers", "#24a148"],
  ].map(([name, title, color]) => ({ name, title, color }));

  const CLIPS = [
    ["rimble-launcher.io", "18文字 · たった今"],
    ["git push origin master", "22文字 · 3分前"],
    ["来週の打ち合わせは火曜 15:00 からです。", "21文字 · 12分前"],
    ["SELECT * FROM users WHERE id = 42;", "34文字 · 1時間前"],
    ["〒100-0001 東京都千代田区千代田1-1", "24文字 · 2日前"],
  ].map(([text, detail]) => ({ text, detail }));

  const VISIBLE_ROWS = 6;
  const MAX_RESULTS = 8;

  // ---- Calculator (mirrors src/calc.rs) ----
  const FULL_WIDTH = { "＋": "+", "－": "-", "−": "-", "＊": "*", "×": "*", "／": "/", "÷": "/",
    "（": "(", "）": ")", "．": ".", "＾": "^", "％": "%", "　": " " };

  function normalize(text) {
    return [...text]
      .filter((c) => c !== "," && c !== "，")
      .map((c) => {
        const code = c.charCodeAt(0);
        if (code >= 0xff10 && code <= 0xff19) return String.fromCharCode(code - 0xff10 + 48);
        return FULL_WIDTH[c] ?? (c === "x" || c === "X" ? "*" : c);
      })
      .join("");
  }

  function tokenize(text) {
    const tokens = [];
    for (let i = 0; i < text.length; ) {
      const c = text[i];
      if (c === " ") { i++; continue; }
      if ("+-*/%^()".includes(c)) { tokens.push(c); i++; continue; }
      if (/[0-9.]/.test(c)) {
        let j = i;
        while (j < text.length && /[0-9.]/.test(text[j])) j++;
        const n = Number(text.slice(i, j));
        if (Number.isNaN(n)) return null;
        tokens.push(n);
        i = j;
        continue;
      }
      return null;
    }
    return tokens;
  }

  function evaluate(tokens) {
    let pos = 0;
    const peek = () => tokens[pos];
    const take = (ops) => (ops.includes(peek()) ? tokens[pos++] : null);
    const expr = () => {
      let v = term();
      for (let op; v !== null && (op = take(["+", "-"])); ) {
        const r = term();
        v = r === null ? null : op === "+" ? v + r : v - r;
      }
      return v;
    };
    const term = () => {
      let v = unary();
      for (let op; v !== null && (op = take(["*", "/", "%"])); ) {
        const r = unary();
        if (r === null || (op !== "*" && r === 0)) return null;
        v = op === "*" ? v * r : op === "/" ? v / r : v % r;
      }
      return v;
    };
    const unary = () => {
      const op = take(["+", "-"]);
      if (op === "-") { const v = unary(); return v === null ? null : -v; }
      if (op === "+") return unary();
      return power();
    };
    const power = () => {
      const base = primary();
      if (base !== null && take(["^"])) {
        const e = unary();
        return e === null ? null : base ** e;
      }
      return base;
    };
    const primary = () => {
      const t = tokens[pos++];
      if (typeof t === "number") return t;
      if (t === "(") {
        const v = expr();
        return v !== null && take([")"]) ? v : null;
      }
      return null;
    };
    const value = expr();
    return value !== null && pos === tokens.length && Number.isFinite(value) ? value : null;
  }

  function formatNumber(v) {
    const m = Math.abs(v);
    if (m >= 1e15 || (m !== 0 && m < 1e-10)) return v.toExponential().replace("e+", "e");
    if (Number.isInteger(v)) return String(v === 0 ? 0 : v);
    return v.toFixed(10).replace(/0+$/, "").replace(/\.$/, "");
  }

  function calculate(input) {
    const tokens = tokenize(normalize(input));
    if (!tokens) return null;
    const hasParen = tokens.includes("(");
    const hasOperator = tokens.slice(1).some((t) => typeof t === "string" && t !== "(" && t !== ")");
    if (!tokens.some((t) => typeof t === "number") || !(hasParen || hasOperator)) return null;
    const value = evaluate(tokens);
    return value === null ? null : formatNumber(value);
  }

  // ---- Ranking (mirrors src/fuzzy.rs, simplified) ----
  function score(query, candidate) {
    const q = query.toLowerCase().replace(/\s+/g, "");
    const c = candidate.toLowerCase();
    if (!q) return null;
    if (c === q) return 10000;
    if (c.startsWith(q)) return 5000 - c.length;
    const at = c.indexOf(q);
    if (at >= 0) return 3000 - at * 10 - c.length;
    let qi = 0, total = 1000 - c.length, last = -1;
    for (let i = 0; i < c.length && qi < q.length; i++) {
      if (c[i] !== q[qi]) continue;
      total += 10 + (i === 0 || c[i - 1] === " " ? 15 : 0) + (last === i - 1 ? 5 : -(i - last - 1));
      last = i;
      qi++;
    }
    return qi === q.length ? total : null;
  }

  const EXAMPLES = [
    ["1+5", "計算してみる"],
    ["vsc", "頭文字でアプリを探す"],
    ["設定", "日本語名で探す"],
  ];

  function exampleItems() {
    return EXAMPLES.map(([query, label]) => ({
      kind: "example", title: query, subtitle: `${label} — 選ぶと入力されます`, mark: "?", color: "rgba(255,255,255,0.18)",
      action: () => { input.value = query; refresh(); input.focus(); },
    }));
  }

  function launcherItems(query) {
    const q = query.trim();
    if (!q) return exampleItems();
    const items = [];
    const result = calculate(q);
    if (result !== null) {
      items.push({ kind: "calc", title: result, subtitle: `${q} の計算結果 — Enter でコピー`,
        mark: "=", color: "#8e3cf7", action: () => copy(result) });
    }
    APPS.map((app) => ({ app, s: Math.max(score(q, app.name) ?? -Infinity, score(q, app.title) ?? -Infinity) }))
      .filter(({ s }) => s > -Infinity)
      .sort((a, b) => b.s - a.s || a.app.title.length - b.app.title.length)
      .slice(0, MAX_RESULTS)
      .forEach(({ app }) => items.push({
        kind: "app", title: app.title, subtitle: `/Applications/${app.name}.app`,
        mark: app.title.slice(0, 1), color: app.color,
        action: () => say(`${app.title} を開きます（デモなので実際には開きません）`),
      }));
    return items;
  }

  function clipboardItems(query) {
    const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
    return CLIPS.filter((c) => terms.every((t) => c.text.toLowerCase().includes(t))).map((clip) => ({
      kind: "clip", title: clip.text, subtitle: clip.detail, mark: "⧉", color: "#5f5b7d",
      action: () => copy(clip.text, "元のアプリに貼り付けます。ここではクリップボードにコピーしました"),
    }));
  }

  // ---- UI ----
  const root = document.querySelector("[data-demo]");
  if (!root) return;
  const input = root.querySelector("input");
  const list = root.querySelector("[role=listbox]");
  const status = root.querySelector("[data-status]");
  const modeButtons = [...root.querySelectorAll("[data-mode]")];
  const placeholders = {
    launcher: "ここに入力してみてください",
    clipboard: "クリップボード履歴を検索",
  };

  let mode = "launcher";
  let items = [];
  let selected = 0;
  let scroll = 0;

  function say(text) {
    status.textContent = text;
  }

  async function copy(text, message = `${text} をコピーしました`) {
    try {
      await navigator.clipboard.writeText(text);
      say(message);
    } catch {
      say("このブラウザではコピーできませんでした");
    }
  }

  function el(tag, className = "", text = "") {
    const node = document.createElement(tag);
    if (className) node.className = className;
    node.textContent = text;
    return node;
  }

  function render() {
    list.replaceChildren();
    items.slice(scroll, scroll + VISIBLE_ROWS).forEach((item, offset) => {
      const index = scroll + offset;
      const li = document.createElement("li");
      li.className = "result";
      li.id = `demo-result-${index}`;
      li.setAttribute("role", "option");
      li.setAttribute("aria-selected", String(index === selected));
      const icon = el("span", "result-icon", item.mark);
      icon.setAttribute("aria-hidden", "true");
      icon.style.background = item.color;
      const text = el("span");
      text.append(el("span", "result-title", item.title), el("span", "result-subtitle", item.subtitle));
      const hint = el("span", "result-hint", index === selected ? "↩" : "");
      hint.setAttribute("aria-hidden", "true");
      li.append(icon, text, hint);
      li.addEventListener("mousemove", () => { if (selected !== index) { selected = index; render(); } });
      li.addEventListener("click", () => { selected = index; execute(); });
      list.append(li);
    });
    input.setAttribute("aria-activedescendant", items.length ? `demo-result-${selected}` : "");
    input.setAttribute("aria-expanded", String(items.length > 0));
  }

  function refresh() {
    items = mode === "launcher" ? launcherItems(input.value) : clipboardItems(input.value);
    selected = 0;
    scroll = 0;
    if (mode === "launcher" && input.value.trim() && items.length === 0) say("一致するアプリがありません");
    else say("");
    render();
  }

  function move(delta) {
    if (!items.length) return;
    selected = Math.min(Math.max(selected + delta, 0), items.length - 1);
    if (selected < scroll) scroll = selected;
    if (selected >= scroll + VISIBLE_ROWS) scroll = selected - VISIBLE_ROWS + 1;
    render();
  }

  function execute() {
    items[selected]?.action();
  }

  function setMode(next) {
    mode = next;
    modeButtons.forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.mode === mode)));
    input.placeholder = placeholders[mode];
    input.value = "";
    say("");
    refresh();
    input.focus();
  }

  input.addEventListener("input", refresh);
  input.addEventListener("keydown", (event) => {
    if (event.isComposing) return; // let the IME handle Enter and arrows while composing
    const actions = { ArrowDown: () => move(1), ArrowUp: () => move(-1), Enter: execute,
      Escape: () => { input.value = ""; refresh(); } };
    const action = actions[event.key];
    if (action) {
      event.preventDefault();
      action();
    }
  });
  modeButtons.forEach((b) => b.addEventListener("click", () => setMode(b.dataset.mode)));
  input.placeholder = placeholders[mode];
  refresh();
})();
