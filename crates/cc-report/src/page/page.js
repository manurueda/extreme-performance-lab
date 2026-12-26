"use strict";
// Draws what `cc-report` worked out. It counts nothing by itself that somebody would take for a result: medians,
// intervals and answers come made. Every name comes from somebody else, so text only gets in as text.
(() => {
  const NS = "http://www.w3.org/2000/svg";
  const $ = (id) => document.getElementById(id);
  const UNKNOWN = "unknown";
  let data = JSON.parse($("data").textContent);

  // --- Making elements.

  function put(node, attributes, children) {
    for (const [name, value] of Object.entries(attributes || {})) {
      if (value === undefined || value === null || value === false) continue;
      if (name === "text") node.textContent = value;
      else if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
      else if (name === "class") node.setAttribute("class", value);
      else node.setAttribute(name, value === true ? "" : value);
    }
    for (const child of children.flat(Infinity)) {
      if (child === undefined || child === null || child === false) continue;
      node.append(typeof child === "object" ? child : document.createTextNode(String(child)));
    }
    return node;
  }
  const h = (tag, attributes, ...children) => put(document.createElement(tag), attributes, children);
  const s = (tag, attributes, ...children) => put(document.createElementNS(NS, tag), attributes, children);

  // --- Numbers as people read them: the same as `say.rs`.

  function digits(value) {
    const size = Math.abs(value);
    const places = size >= 99.95 ? 0 : size >= 9.995 ? 1 : size >= 0.9995 || size === 0 ? 2 : 3;
    const text = value.toFixed(places);
    return text.includes(".") ? text.replace(/0+$/, "").replace(/\.$/, "") : text;
  }
  function time(ms) {
    if (ms < 0) return "-" + time(-ms);
    if (ms < 999.5) return digits(ms) + " ms";
    if (ms < 59950) return digits(ms / 1000) + " s";
    const seconds = Math.round(ms / 1000);
    const two = (n) => String(n).padStart(2, "0");
    if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${two(seconds % 60)}s`;
    const minutes = Math.round(ms / 60000);
    return `${Math.floor(minutes / 60)}h ${two(minutes % 60)}m`;
  }
  function bytes(value) {
    for (const unit of ["B", "KiB", "MiB", "GiB"]) {
      if (Math.abs(value) < 1023.5) return `${digits(value)} ${unit}`;
      value /= 1024;
    }
    return digits(value) + " TiB";
  }
  const count = (value) =>
    Math.abs(value) < 999.5 ? digits(value) : value.toFixed(0).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const percent = (share) => (share * 100).toFixed(1).replace(/\.0$/, "") + "%";
  const times = (value) => value.toFixed(2) + "x";
  function usd(value) {
    if (value < 0) return "-" + usd(-value);
    // It would be rounded to nothing, and it is not.
    if (value > 0 && value < 0.00005) return "<$0.0001";
    return "$" + value.toFixed(value === 0 || value >= 1 ? 2 : 4);
  }
  const PRESSURE = ["normal", "warning", "critical"], HEAT = ["nominal", "fair", "serious", "critical"];
  const isLevel = (metric) => /^(memory_pressure|thermal)_(worst|level)$/.test(metric);
  function level(words, value) {
    const [low, high] = [words[Math.floor(value)], words[Math.ceil(value)]];
    if (!low || !high) return count(value);
    return low === high ? low : `${low} to ${high}`;
  }
  function number(metric, value) {
    if (value === undefined || value === null || !Number.isFinite(value)) return UNKNOWN;
    const words = metric.split("_");
    const has = (word) => words.includes(word);
    if (has("tps") || metric.endsWith("_per_s")) return count(value) + "/s";
    if (metric.endsWith("_per_h")) return count(value) + "/h";
    if (has("ms")) return time(value);
    if (has("bytes")) return bytes(value);
    if (has("usd")) return usd(value);
    if (has("mj")) return count(value / 1000) + " J";
    if (has("ratio") || has("share") || has("rate")) return percent(value);
    if (metric.startsWith("memory_pressure")) return level(PRESSURE, value);
    if (metric.startsWith("thermal")) return level(HEAT, value);
    if (metric.endsWith("_c")) return digits(value) + " °C";
    return count(value);
  }
  // A value is {known}, {estimated: {value, method}} or {unknown: why}.
  const valueOf = (o) => (!o ? undefined : "known" in o ? o.known : "estimated" in o ? o.estimated.value : undefined);
  const observed = (metric, o) =>
    valueOf(o) === undefined ? UNKNOWN : ("estimated" in o ? "~" : "") + number(metric, valueOf(o));
  const how = (o) =>
    !o ? "nobody says it" : "known" in o ? "measured" : "estimated" in o ? "estimated: " + o.estimated.method : o.unknown;
  const range = (i, show) => (i ? `${show(i.low)} to ${show(i.high)}` : "too few runs for an interval");
  const when = (utc) => (utc ? utc.slice(0, 16).replace("T", " ") + " UTC" : UNKNOWN);

  // --- What is chosen. It is in the address, so a link says it.

  const chosen = Object.fromEntries(new URLSearchParams(location.hash.slice(1)));
  const reports = new Map(Object.entries(data.timelines || {}));
  const opened = new Set();
  const cursors = new Map();
  const drawn = new Map();
  const section = () => data.datasets.find((one) => one.dataset === chosen.dataset) || data.datasets[0];
  const experiment = () => {
    const all = section()?.experiments || [];
    return all.find((one) => one.id === chosen.experiment) || all[0];
  };
  const allRuns = () => {
    const here = section();
    return here ? here.experiments.flatMap((one) => one.results).concat(here.runs) : [];
  };
  function choose(change) {
    Object.assign(chosen, change);
    for (const key of Object.keys(chosen)) if (!chosen[key]) delete chosen[key];
    history.replaceState(null, "", "#" + new URLSearchParams(chosen));
    draw();
  }
  function kept(name, value) {
    // A page that opens from a file may not be allowed to keep anything.
    try {
      if (value === undefined) return localStorage.getItem(name);
      localStorage.setItem(name, value);
    } catch { /* then it is only for now */ }
    return null;
  }
  let theme = kept("cc-lab-theme");
  let patterns = kept("cc-lab-patterns") === "yes";
  if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme;
  const isDark = () =>
    (document.documentElement.dataset.theme || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light")) === "dark";

  // --- Parts that everything uses.

  const invented = () => ({ demo: "DEMO, INVENTED", simulated: "SIMULATED" })[section()?.dataset];
  const heading = (tag, text, quiet) => [
    h(tag, {}, invented() && h("span", { class: "tag", text: invented() }), text),
    quiet && h("p", { class: "quiet", text: quiet }),
  ];

  // Columns are {name, n, long}, and a cell is text or an element.
  function table(columns, rows, options = {}) {
    const cell = (value, column, at) =>
      h(at === 0 ? "th" : "td", {
        role: at === 0 ? "rowheader" : "cell", scope: at === 0 ? "row" : null, "data-name": column.name,
        class: [column.n && "n", column.long && "long"].filter(Boolean).join(" ") || null,
      }, h("div", {}, value));
    return h("div", { class: "scroll", tabindex: "0", role: "group", "aria-label": options.label || "Table" },
      h("table", { role: "table", class: options.stack ? "stack" : options.pin ? "pin" : null },
        h("thead", { role: "rowgroup" }, h("tr", { role: "row" }, columns.map((column) =>
          h("th", { role: "columnheader", scope: "col", class: column.n ? "n" : null, text: column.name })))),
        h("tbody", { role: "rowgroup" }, rows.map((row) =>
          h("tr", { role: "row", class: row.on ? "on" : null }, (row.cells || row).map((one, at) => cell(one, columns[at], at)))))));
  }
  function details(key, name, make) {
    const node = h("details", { open: opened.has(key), "data-key": key }, h("summary", { id: "open-" + key, text: name }));
    const fill = () => { if (node.childElementCount === 1) node.append(make()); };
    if (opened.has(key)) fill();
    node.addEventListener("toggle", () => {
      if (node.open) { opened.add(key); fill(); } else opened.delete(key);
    });
    return node;
  }
  const runButton = (id, label) =>
    h("button", { class: "link", type: "button", onclick: () => { choose({ run: id }); $("run")?.scrollIntoView(); }, text: label || id });

  const tip = $("tip");
  function show(lines, x, y) {
    tip.replaceChildren(h("b", { text: lines[0] }), ...lines.slice(1).filter(Boolean).map((text) => h("span", { text })));
    tip.hidden = false;
    const box = tip.getBoundingClientRect();
    tip.style.left = Math.max(4, Math.min(x + 14, innerWidth - box.width - 8)) + "px";
    tip.style.top = Math.max(4, y + box.height + 20 > innerHeight ? y - box.height - 12 : y + 14) + "px";
  }
  const hide = () => { tip.hidden = true; };

  // Makes a drawing answer to the pointer and to the arrows. `items` are {x, y, w, h, lines, run}, and `near` takes the
  // one that is closest and not only the one below the pointer.
  function alive(svg, id, items, options = {}) {
    if (!items.length) return svg;
    const cursor = s("rect", { class: "cursor", rx: 3, visibility: "hidden" });
    const hair = options.hair && s("line", { class: "hair", y1: options.hair[0], y2: options.hair[1], visibility: "hidden" });
    svg.append(cursor, hair || "");
    put(svg, { id, tabindex: "0", role: "group" }, []);
    svg.setAttribute("aria-label", `${options.label}. ${items.length} values: the arrow keys go from one to the next.`);
    let at = -1;
    const mark = (n) => {
      at = n;
      const one = items[n];
      if (hair) put(hair, { x1: one.x, x2: one.x, visibility: "visible" }, []);
      else put(cursor, { x: one.x - 2, y: one.y - 2, width: one.w + 4, height: one.h + 4, visibility: "visible" }, []);
    };
    const leave = () => {
      cursor.setAttribute("visibility", "hidden");
      hair?.setAttribute("visibility", "hidden");
      hide();
    };
    const place = (event) => {
      const box = svg.getBoundingClientRect();
      const [x, y] = [event.clientX - box.left, event.clientY - box.top];
      let best = -1, least = options.near ?? 0.5;
      items.forEach((one, n) => {
        const dx = Math.max(one.x - x, 0, x - one.x - one.w);
        const dy = options.hair ? 0 : Math.max(one.y - y, 0, y - one.y - one.h);
        const far = Math.hypot(dx, dy);
        if (far < least || (far === least && best >= 0 && one.w < items[best].w)) [best, least] = [n, far];
      });
      return best;
    };
    svg.addEventListener("pointermove", (event) => {
      const n = place(event);
      if (n < 0) return leave();
      mark(n);
      show(items[n].lines, event.clientX, event.clientY);
    });
    svg.addEventListener("pointerleave", leave);
    svg.addEventListener("click", (event) => {
      const n = place(event);
      if (n >= 0 && items[n].run) choose({ run: items[n].run });
    });
    const tell = (n) => {
      mark(n);
      cursors.set(id, n);
      const box = svg.getBoundingClientRect();
      show(items[n].lines, box.left + items[n].x + (items[n].w || 0) / 2, box.top + items[n].y + (items[n].h || 0));
      $("said").textContent = items[n].lines.filter(Boolean).join(", ");
    };
    svg.addEventListener("keydown", (event) => {
      const last = items.length - 1;
      const next = {
        ArrowRight: Math.min(at + 1, last), ArrowLeft: Math.max(at - 1, 0), Home: 0, End: last,
        ArrowDown: options.down ? options.down(Math.max(at, 0), 1) : Math.min(at + 1, last),
        ArrowUp: options.down ? options.down(Math.max(at, 0), -1) : Math.max(at - 1, 0),
      }[event.key];
      if (next !== undefined) { event.preventDefault(); tell(next); }
      else if (event.key === "Escape") { cursors.delete(id); leave(); }
      else if (event.key === "Enter" && items[at]?.run) choose({ run: items[at].run });
    });
    svg.addEventListener("blur", () => { cursors.delete(id); leave(); });
    svg.tell = () => { if (cursors.has(id)) tell(Math.min(cursors.get(id), items.length - 1)); };
    return svg;
  }

  // Round numbers for an axis. Times go by seconds, minutes and hours.
  function ticks(low, high, metric, most) {
    const span = high - low || 1;
    let steps;
    if (metric.split("_").includes("ms") && span > 5000) {
      steps = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400, 28800, 86400].map((n) => n * 1000);
    } else if (isLevel(metric)) {
      steps = [1];
    } else if (metric.includes("bytes")) {
      steps = Array.from({ length: 50 }, (_, n) => 2 ** n);
    } else {
      const ten = 10 ** Math.floor(Math.log10(span / most));
      steps = [1, 2, 5, 10, 20].map((n) => n * ten);
    }
    const step = steps.find((n) => span / n <= most) || span;
    const all = [];
    for (let at = Math.ceil(low / step - 1e-9) * step; at <= high + step * 1e-9; at += step) all.push(at);
    return all;
  }
  function axisX(svg, scale, low, high, metric, top, bottom, wide) {
    for (const at of ticks(low, high, metric, Math.max(2, Math.floor(wide / 90)))) {
      const x = scale(at);
      svg.append(s("line", { class: "grid", x1: x, x2: x, y1: top, y2: bottom }),
        s("text", { x, y: bottom + 15, "text-anchor": "middle", text: number(metric, at) }));
    }
  }
  // A name can be as long as somebody wants, and a drawing cannot. The whole one is in the table and in the tip.
  const cut = (text, room) => (text.length * 6.8 <= room ? text : text.slice(0, Math.max(1, Math.floor(room / 6.8) - 1)) + "…");
  // Something of a width that nobody knows yet: it is drawn when it is in the page.
  const toDraw = [];
  function chart(make) {
    const node = h("div", {});
    toDraw.push(() => node.replaceChildren(make(Math.max(240, Math.floor(node.getBoundingClientRect().width)))));
    return node;
  }

  // --- The score.

  function scoreboard(here) {
    const rows = here.scoreboard.rows.map((row) => {
      const verdict = { adopt: ["✓ adopt", "good"], reject: ["✕ reject", "bad"], not_enough: ["? not enough", "unsure"] }[row.answer];
      return {
        on: row.experiment === experiment()?.id,
        cells: [
          h("button", { class: "link", type: "button", id: `score-${row.experiment}-${row.arm}`,
            onclick: () => choose({ experiment: row.experiment, arm: row.role === "baseline" ? "" : row.arm }) },
          `${row.experiment} / ${row.arm}`),
          [h("b", { text: `${row.accepted} of ${row.runs}` })],
          [row.success ? percent(row.success.estimate) : UNKNOWN, " ", h("span", { class: "soft", text: row.success ? range(row.success, percent) : "" })],
          row.repetitions,
          [number(row.metric, row.median), " ", h("span", { class: "soft", text: `${row.metric}, ${range(row.interval, (v) => number(row.metric, v))}` })],
          row.role === "baseline" ? "the baseline"
            : row.speedup ? [times(row.speedup.estimate), " ", h("span", { class: "soft", text: range(row.speedup, times) })] : UNKNOWN,
          number("agents", row.agents_peak), number("tps", row.tps_task),
          number("cpu_ratio", row.cpu_ratio), number("memory_used_bytes", row.memory_used_bytes),
          observed("cost_usd", row.cost_per_accepted_usd),
          verdict ? h("span", { class: "verdict " + verdict[1], text: verdict[0] }) : "",
        ],
      };
    });
    return [
      ...heading("h2", "Scoreboard", "Every arm of every experiment. Medians are of accepted runs, and next to each is how many were accepted, of how many."),
      rows.length ? table([{ name: "Arm" }, { name: "Accepted", n: true }, { name: "Success" }, { name: "Repetitions", n: true },
        { name: "Median" }, { name: "Times better" }, { name: "Agents, peak", n: true }, { name: "Tokens/s, all", n: true },
        { name: "Processors", n: true }, { name: "Memory, most", n: true },
        { name: "Cost/accepted", n: true }, { name: "Answer" }], rows, { stack: true, label: "Scoreboard" })
        : h("p", { class: "card", text: "No experiment has runs yet." }),
      here.scoreboard.alone > 0 && h("p", { class: "quiet", text: `Of no experiment, and only in the list of runs: ${here.scoreboard.alone}.` }),
    ];
  }

  // --- An experiment.

  const metricOf = (report) => (chosen.metric && report.results.some((run) => chosen.metric in run.values) ? chosen.metric : report.metric);

  // An arm has a verdict for the tasks to develop with and one for those kept apart, if there are both.
  const againstKey = (one) => one.arm + ({ development: ", tasks to develop with", reserved: ", tasks kept apart" }[one.split] || "");
  const theOther = (report) => report.against.find((one) => againstKey(one) === chosen.arm) ||
    report.against.findLast((one) => one.arm === chosen.arm) || report.against[0];

  function answer(report) {
    const against = theOther(report);
    const side = (name, one, reps) => one && h("li", {}, h("b", { text: name + ": " }),
      `${number(report.metric, one.summary?.median)}, ${one.accepted} of ${one.runs} accepted, ${reps} repetitions`);
    const arm = (name) => report.arms.find((one) => one.name === name);
    const baseline = report.arms.find((one) => one.role === "baseline");
    const notes = h("ul", { class: "notes" }, [...(against?.verdict?.notes || []).slice(against?.verdict?.plans?.differ ? 1 : 0), ...report.notes].map((text) => h("li", {}, coded(text))));
    const title = heading("h2", `${report.id}${report.title ? ": " + report.title : ""}`, report.hypothesis && "Expected: " + report.hypothesis);
    if (!against?.verdict) {
      return [...title, h("div", { class: "card" },
        h("p", { text: against ? "No verdict: " + against.why_not : "There is no verdict." }),
        h("ul", {}, report.arms.map((one) => side(one.name, one.side, one.repetitions))), notes)];
    }
    const { verdict } = against;
    const found = verdict.comparison;
    const speedup = report.metric === "rmst_ms" ? found.restricted?.speedup : found.speedup;
    const words = { adopt: ["✓", "Adopt, if a person approves it", "good"], reject: ["✕", "Reject", "bad"],
      not_enough: ["?", "Not enough to tell", "unsure"] }[verdict.answer];
    const holds = { yes: ["✓ holds", "good"], no: ["✕ fails", "bad"], unsure: ["? unsure", "unsure"] };
    return [...title, h("div", { class: "card answer" },
      h("div", {},
        report.against.length > 1 && h("label", { class: "pick" }, "Arm", h("select", { id: "arm", onchange: (event) => choose({ arm: event.target.value }) },
          report.against.map((one) => h("option", { value: againstKey(one), selected: one === against, text: againstKey(one) })))),
        h("p", { class: "hero", text: speedup ? times(speedup.estimate) : UNKNOWN }),
        h("p", {}, `as good as the baseline in ${report.metric}`),
        h("p", { class: "quiet", text: speedup ? `${range(speedup, times)}, at ${percent(speedup.confidence)}` : "there are too few accepted runs" }),
        h("ul", {}, side(baseline?.name, found.baseline, baseline?.repetitions),
          side(against.arm, found.candidate, arm(against.arm)?.repetitions))),
      h("div", {},
        h("p", { class: "verdict " + words[2] }, h("span", { "aria-hidden": "true", text: words[0] }), words[1]),
        h("ul", { class: "reasons" }, verdict.reasons.map((one) =>
          h("li", {}, h("span", { class: "verdict " + holds[one.holds][1], text: holds[one.holds][0] }), h("span", {}, coded(one.why)))),
        // The first of the notes. It decides nothing, and whoever decides has to read it.
        verdict.plans?.differ && h("li", {}, h("span", { class: "verdict unsure", text: "! read" }), h("span", {}, coded(verdict.notes[0])))),
        notes))];
  }

  const runLines = (run, metric) => [
    number(metric, run.values[metric]) + (run.estimated.includes(metric) ? ", estimated" : ""),
    `${run.arm}, ${run.outcome}`, run.why, `${run.task}, block ${run.block}`, when(run.at), run.run_id,
    ...run.left_out.map((why) => "left out: " + why),
  ];
  // Each arm has a colour and a shape, the same in every chart. After three of them the rest look alike and have a name.
  function armMark(report, name, x, y) {
    const others = report.arms.filter((arm) => arm.role !== "baseline").map((arm) => arm.name), n = others.indexOf(name);
    if (n < 0) return s("circle", { class: "dot f0", cx: x, cy: y, r: 5 });
    if (n === 0) return s("rect", { class: "dot f1", x: x - 5, y: y - 5, width: 10, height: 10 });
    if (n === 1) return s("path", { class: "dot f2", d: `M${x} ${y - 7}l6.5 12h-13z` });
    if (n === 2) return s("path", { class: "dot f3", d: `M${x} ${y - 7}l7 7l-7 7l-7 -7z` });
    return s("circle", { class: "ring", cx: x, cy: y, r: 4 });
  }
  function armLegend(report, more) {
    const key = (name, label) => h("span", {}, s("svg", { width: 16, height: 16 }, armMark(report, name, 8, 8)), label || name);
    const baseline = report.arms.filter((arm) => arm.role === "baseline"), others = report.arms.filter((arm) => arm.role !== "baseline");
    return h("div", { class: "legend" }, [...baseline, ...others.slice(0, 3)].map((arm) => key(arm.name)),
      others.length > 3 && key(others[3].name, `the other ${others.length - 3}`), more);
  }
  // What somebody wrote between backticks is a name.
  const coded = (text) => text.split("`").map((part, n) => (n % 2 ? h("code", { text: part }) : part));
  const cross = (x, y) => s("path", { class: "cross", d: `M${x - 4} ${y - 4}l8 8m0 -8l-8 8` });

  // Each run is a point, and those without a result have a place of their own where nobody reads them as a time.
  function distribution(report) {
    const metric = metricOf(report);
    const arms = report.arms.filter((arm) => report.results.some((run) => run.arm === arm.name));
    const good = (run) => run.valid && run.outcome === "accepted" && metric in run.values;
    const values = report.results.filter(good).map((run) => run.values[metric]);
    const failed = report.results.filter((run) => !good(run));
    if (!report.results.length) return [];
    const figure = h("figure", {}, h("figcaption", {}, heading("h3", `Every run, by ${metric}`,
      "Each point is an accepted run. The thick line is the median, and the thin one is its interval.")));
    figure.append(chart((wide) => {
      const row = 74, top = 6, tall = arms.length * row, aside = failed.length ? Math.min(150, wide * 0.3) : 12;
      const [least, most] = values.length ? [Math.min(...values), Math.max(...values)] : [0, 1];
      const room = (most - least || Math.abs(most) || 1) * 0.06;
      const [low, high] = [least - room, most + room], right = wide - aside;
      const scale = (value) => 12 + ((value - low) / (high - low)) * (right - 24);
      const svg = s("svg", { class: "chart", height: tall + top + 24, width: wide });
      if (values.length) axisX(svg, scale, low, high, metric, top, tall + top, right);
      if (failed.length) {
        svg.append(s("line", { class: "axis", x1: right + 6, x2: right + 6, y1: top, y2: tall + top }),
          s("text", { x: right + 14, y: tall + top + 15, text: wide < 480 ? "no result" : "no accepted result" }));
      }
      const items = [];
      arms.forEach((arm, n) => {
        const y = top + n * row, middle = y + 46;
        const runs = report.results.filter((run) => run.arm === arm.name);
        const mine = metric === report.metric ? arm.side.summary?.median : arm.medians[metric]?.[0];
        const tail = `  ${number(metric, mine)}, ${arm.side.accepted} of ${arm.side.runs}`;
        svg.append(s("text", { class: "ink", x: 12, y: y + 16 }, cut(arm.name, right - 24 - tail.length * 6.8), s("tspan", { fill: "var(--ink-2)", text: tail })));
        svg.append(s("line", { class: "axis", x1: 12, x2: right - 12, y1: y + row, y2: y + row }));
        runs.filter(good).forEach((run, k) => {
          const x = scale(run.values[metric]), at = middle + ((k * 7) % 5 - 2) * 4;
          svg.append(armMark(report, arm.name, x, at));
          items.push({ x: x - 5, y: at - 5, w: 10, h: 10, lines: runLines(run, metric), run: run.run_id });
        });
        runs.filter((run) => !good(run)).forEach((run, k) => {
          const across = Math.max(1, Math.floor((aside - 24) / 14));
          const x = right + 20 + (k % across) * 14, at = middle - 12 + (Math.floor(k / across) % 3) * 13;
          svg.append(cross(x, at));
          items.push({ x: x - 5, y: at - 5, w: 10, h: 10, lines: runLines(run, metric), run: run.run_id });
        });
        const interval = metric === report.metric && arm.side.median;
        if (interval) svg.append(s("line", { class: "range", x1: scale(interval.low), x2: scale(interval.high), y1: middle, y2: middle }));
        if (mine !== undefined) svg.append(s("line", { class: "median", x1: scale(mine), x2: scale(mine), y1: middle - 14, y2: middle + 14 }));
      });
      return alive(svg, "distribution", items, { near: 14, label: `Every run by ${metric}` });
    }));
    figure.append(armLegend(report, failed.length > 0 && h("span", {}, s("svg", { width: 12, height: 12 }, cross(6, 6)), `failed, or does not count: ${failed.length}`)));
    figure.append(details("arms", "The arms as a table", () => armsTable(report)));
    if (report.arms.some((arm) => arm.memory_pressure || arm.heat || "cpu_ratio" in arm.medians || "memory_used_bytes" in arm.medians)) {
      figure.append(details("machine", "How the machine was", () => machineTable(report)));
    }
    if (report.arms.some((arm) => Object.keys(arm.rules).length)) figure.append(details("rules", "How often each rule was broken", () => rulesTable(report)));
    if (report.at_once.length) figure.append(details("at-once", "By how many ran at once", () => atOnceTable(report)));
    if (report.ends.length) figure.append(details("ends", "Where more at once were not tried", () => endsTable(report)));
    return [figure];
  }

  // What the machine went through for each arm. Of the pressure and the heat, the worst of all the runs that count.
  function machineTable(report) {
    const of = (arm, metric) => number(metric, arm.medians[metric]?.[0]);
    const strain = (one, metric) => (!one ? UNKNOWN : one.over === 0 ? `${number(metric, one.worst)} in all ${one.runs}`
      : `${number(metric, one.worst)}: over normal in ${one.over} of ${one.runs}${one.share === null ? "" : `, up to ${percent(one.share)} of the time`}`);
    return table([{ name: "Arm" }, { name: "Processors, median", n: true }, { name: "Memory, median of the most", n: true }, { name: "Swap, median of the most", n: true },
      { name: "Memory pressure, the worst", long: true }, { name: "Heat, the worst", long: true }, { name: "Temperature, the most", n: true }],
    report.arms.filter((arm) => arm.side.runs > 0).map((arm) => [arm.name, of(arm, "cpu_ratio"), of(arm, "memory_used_bytes"), of(arm, "swap_used_bytes"),
      strain(arm.memory_pressure, "memory_pressure_worst"), strain(arm.heat, "thermal_worst"), number("temperature_c", arm.temperature_c)]),
    { stack: true, label: "How the machine was" });
  }

  // Of all the runs that count, accepted or not.
  function rulesTable(report) {
    const names = [...new Set(report.arms.flatMap((arm) => Object.keys(arm.rules)))].sort();
    return table([{ name: "Rule", long: true }, { name: "Arm" }, { name: "Broken", n: true }, { name: "Kept", n: true }, { name: "Nothing to keep", n: true }, { name: "Unknown", n: true }],
      names.flatMap((name) => report.arms.filter((arm) => arm.rules[name]).map((arm) => {
        const one = arm.rules[name];
        return [name, arm.name, one.broken, one.kept, one.does_not_apply, one.unknown].map(String);
      })), { stack: true, label: "How often each rule was broken" });
  }

  function atOnceTable(report) {
    const others = [...new Set(report.at_once.flatMap((one) => Object.keys(one.others)))];
    const far = (metric, one) => ("unknown" in one.p95 && one.samples > 0 ? `${one.samples} of 20 requests` : observed(metric, one.p95));
    // What only Claude Code has is not there if no level says it.
    const model = report.at_once.some((one) => valueOf(one.tps_together) !== undefined || one.request_ms.samples > 0 || one.ttft_ms.samples > 0);
    return table([{ name: "Arm" }, { name: "At once", n: true }, { name: "Accepted", n: true }, { name: "Accepted/hour", n: true },
      { name: "Median", n: true }, ...(model ? ["Tokens/s, all together", "Request, median", "Request, p95", "First event, median", "First event, p95"] : [])
        .map((name) => ({ name, n: true })), ...others.map((name) => ({ name, n: true }))],
    report.at_once.map((one) => [one.arm, one.copies, `${one.accepted} of ${one.runs}`, observed("goodput_per_h", one.goodput_per_h),
      number(report.metric, one.median), ...(model ? [observed("tps_together", one.tps_together), observed("request_ms", one.request_ms.p50), far("request_ms", one.request_ms),
        observed("ttft_ms", one.ttft_ms.p50), far("ttft_ms", one.ttft_ms)] : []), ...others.map((name) => number(name, one.others[name]))]), { label: "By how many ran at once" });
  }

  function endsTable(report) {
    return table([{ name: "Arm" }, { name: "Task" }, { name: "At once", n: true }, { name: "Blocks", n: true }, { name: "Why", long: true }],
      report.ends.map((one) => [one.arm, one.task, one.copies, one.blocks, one.why]), { stack: true, label: "Where more at once were not tried" });
  }

  function armsTable(report) {
    const metric = report.metric, of = (arm, pick) => number(metric, arm.side.summary?.[pick]);
    const p95 = (arm) => (arm.side.summary ? ("unknown" in arm.side.summary.p95 ? arm.side.summary.p95.unknown : observed(metric, arm.side.summary.p95)) : UNKNOWN);
    return table([{ name: "Arm" }, { name: "Accepted", n: true }, { name: "Median", n: true }, { name: "Interval" }, { name: "p95", long: true },
      { name: "Min", n: true }, { name: "Max", n: true }, { name: "IQR", n: true }, { name: "Mean, failures inside", n: true },
      { name: "Cost/accepted", n: true }, { name: "Tokens/accepted", n: true }, { name: "Accepted/hour", n: true }, { name: "Left out", n: true }],
    report.arms.map((arm) => [arm.name, `${arm.side.accepted} of ${arm.side.runs}`, of(arm, "median"),
      range(arm.side.median, (v) => number(metric, v)), p95(arm), of(arm, "min"), of(arm, "max"), of(arm, "iqr"),
      observed("rmst_ms", arm.rmst_ms), observed("cost_usd", arm.side.cost_per_accepted_usd), observed("tokens", arm.tokens_per_accepted),
      observed("goodput_per_h", arm.goodput_per_h), arm.side.invalid + arm.side.stopped]), { label: "Arms" });
  }

  // How many times better in each task, with its interval, around a line where nothing changes.
  function taskByTask(report) {
    const against = theOther(report);
    const found = against?.verdict?.comparison;
    if (!found || !found.tasks.length) return [];
    const key = (one) => [one.task || "the command", one.cache === "cold" && "cold", one.copies !== 1 && `${one.copies} at once`].filter(Boolean).join(", ");
    const rows = found.tasks.map((one) => ({ name: key(one.key), speedup: one.speedup, one }));
    if (rows.length > 1) rows.push({ name: "all of them", speedup: found.speedup });
    const drawable = rows.filter((row) => row.speedup);
    const figure = h("figure", {}, h("figcaption", {}, heading("h3", `${againstKey(against)}, against the baseline, task by task`,
      "How many times better, with its interval. To the right of the line it is better.")));
    if (drawable.length) figure.append(chart((wide) => {
      const row = 44, tall = rows.length * row, top = 18;
      const low = Math.min(1, ...drawable.map((one) => one.speedup.low)) * 0.92, high = Math.max(1, ...drawable.map((one) => one.speedup.high)) * 1.08;
      const scale = (value) => 12 + (Math.log(value / low) / Math.log(high / low)) * (wide - 24);
      const svg = s("svg", { class: "chart", height: tall + top + 4, width: wide });
      svg.append(s("line", { class: "mark", x1: scale(1), x2: scale(1), y1: top, y2: tall + top }),
        s("text", { x: scale(1), y: 11, "text-anchor": scale(1) < 60 ? "start" : scale(1) > wide - 60 ? "end" : "middle", text: "the same: 1x" }));
      const items = [];
      rows.forEach((one, n) => {
        const y = top + n * row, at = y + 30;
        svg.append(s("text", { class: "ink", x: 12, y: y + 14 }, cut(one.name, wide - 170),
          s("tspan", { fill: "var(--ink-2)", text: "  " + (one.speedup ? `${times(one.speedup.estimate)}, ${range(one.speedup, times)}` : "too few runs") })));
        if (!one.speedup) return;
        const [from, to, middle] = [one.speedup.low, one.speedup.high, one.speedup.estimate].map(scale);
        svg.append(s("line", { class: "range", x1: from, x2: to, y1: at, y2: at }), s("circle", { class: "dot f1", cx: middle, cy: at, r: 6 }));
        items.push({ x: from, y: at - 8, w: to - from, h: 16, lines: [times(one.speedup.estimate), one.name, range(one.speedup, times)] });
      });
      return alive(svg, "tasks", items, { near: 16, label: "Times better, task by task" });
    }));
    const side = (one) => `${number(found.metric, one.summary?.median)} (${one.accepted} of ${one.runs})`;
    figure.append(details("tasks", "As a table", () => table([{ name: "Task" }, { name: "Baseline", n: true }, { name: against.arm, n: true },
      { name: "Times better" }, { name: "With the failures inside" }], rows.map((row) => [row.name,
      side(row.one ? row.one.baseline : found.baseline), side(row.one ? row.one.candidate : found.candidate),
      row.speedup ? `${times(row.speedup.estimate)}, ${range(row.speedup, times)}` : UNKNOWN,
      ((r) => (r?.speedup ? `${times(r.speedup.estimate)}, ${range(r.speedup, times)}` : UNKNOWN))(row.one ? row.one.restricted : found.restricted)]),
    { label: "Task by task" })));
    if (found.alone.length) figure.append(h("p", { class: "quiet", text: "Only one arm did: " + found.alone.map(key).join("; ") }));
    return [figure];
  }

  // Runs one after another as they happened, and a line where a version changed. No more than three colours, and each
  // arm has a shape too.
  function overTime(report) {
    const metric = metricOf(report);
    const runs = report.results.filter((run) => run.valid).slice().sort((a, b) => (a.at < b.at ? -1 : 1));
    const values = runs.filter((run) => metric in run.values && run.outcome === "accepted").map((run) => run.values[metric]);
    if (runs.length < 2 || !values.length) return [];
    const figure = h("figure", {}, h("figcaption", {}, heading("h3", `${metric} over time`, "In the order in which they ran, with the changes of version of Claude Code.")));
    figure.append(chart((wide) => {
      const top = 20, tall = 190, left = 62, [least, most] = [Math.min(...values), Math.max(...values)];
      const room = (most - least || Math.abs(most) || 1) * 0.1, [low, high] = [least - room, most + room];
      const x = (n) => left + 10 + (n / Math.max(1, runs.length - 1)) * (wide - left - 24);
      const y = (value) => top + (1 - (value - low) / (high - low)) * tall;
      const missing = runs.some((run) => !(metric in run.values) || run.outcome !== "accepted");
      const svg = s("svg", { class: "chart", height: top + tall + (missing ? 50 : 26), width: wide });
      for (const at of ticks(low, high, metric, 5)) {
        svg.append(s("line", { class: "grid", x1: left, x2: wide, y1: y(at), y2: y(at) }),
          s("text", { x: left - 8, y: y(at) + 4, "text-anchor": "end", text: number(metric, at) }));
      }
      if (missing) svg.append(s("text", { x: left - 8, y: top + tall + 21, "text-anchor": "end", text: "failed" }));
      const base = top + tall + (missing ? 44 : 20);
      svg.append(s("text", { x: left, y: base, text: runs[0].at.slice(0, 10) }), s("text", { x: wide, y: base, "text-anchor": "end", text: runs.at(-1).at.slice(0, 10) }));
      let said = -Infinity;
      const items = runs.map((run, n) => {
        const good = metric in run.values && run.outcome === "accepted";
        const [px, py] = [x(n), good ? y(run.values[metric]) : top + tall + 17];
        if (n > 0 && run.claude !== runs[n - 1].claude) {
          const at = (px + x(n - 1)) / 2;
          svg.append(s("line", { class: "axis", x1: at, x2: at, y1: top, y2: top + tall }));
          if (at - said > 70) { svg.append(s("text", { x: Math.min(at, wide - 30), y: 12, "text-anchor": "middle", text: run.claude || UNKNOWN })); said = at; }
        }
        svg.append(good ? armMark(report, run.arm, px, py) : cross(px, py));
        return { x: px - 5, y: py - 5, w: 10, h: 10, run: run.run_id, lines: [...runLines(run, metric), run.claude && "Claude Code " + run.claude] };
      });
      return alive(svg, "history", items, { near: 16, label: `${metric} over time` });
    }));
    figure.append(armLegend(report));
    return [figure];
  }

  function everyRun(report) {
    const metric = metricOf(report), all = report.results;
    const make = () => table([{ name: "Run" }, { name: "Arm" }, { name: "Task" }, { name: "Block", n: true }, { name: "Outcome" },
      { name: metric, n: true }, { name: "Cost", n: true }, { name: "What happened", long: true }],
    all.map((run) => ({ on: run.run_id === chosen.run, cells: [runButton(run.run_id), run.arm, run.task, run.block, run.outcome,
      (run.estimated.includes(metric) ? "~" : "") + number(metric, run.values[metric]), number("cost_usd", run.values.cost_usd),
      [run.why, ...run.left_out.map((why) => "left out: " + why)].filter(Boolean).join("; ")] })), { label: "Every run" });
    return [details("results", `Every run as a table: ${all.length}`, make)];
  }

  function changes(here) {
    const all = here.regressions;
    const moved = all.flatMap((one) => one.histories.flatMap((history) => history.eras.filter((era) => era.change).map((era) => ({ one, history, era }))));
    const stale = all.flatMap((one) => one.stale.map((found) => ({ ...found, metric: one.metric })));
    if (!moved.length && !stale.length) return [];
    const words = { worse: ["✕ worse", "bad"], better: ["✓ better", "good"], cannot_tell: ["? within the noise", "unsure"], too_few: ["? too few runs", "unsure"] };
    const from = (list) => list.map((one) => `${one.what} ${one.one} → ${one.other}`).join(", ");
    const rank = ["worse", "better", "cannot_tell", "too_few"];
    moved.sort((a, b) => rank.indexOf(a.era.change.verdict) - rank.indexOf(b.era.change.verdict));
    const name = (one) => `${one.experiment || "no experiment"} / ${one.arm}`;
    return [
      ...heading("h2", "After each change", "The same arm before and after a version changed. The days are others too, so the service may be the reason."),
      moved.length > 0 && table([{ name: "Arm" }, { name: "Metric" }, { name: "What changed", long: true }, { name: "What it did" }, { name: "Why", long: true }],
        moved.map(({ one, history, era }) => [name(history), one.metric, from(era.change.versions),
          h("span", { class: "verdict " + words[era.change.verdict][1], text: words[era.change.verdict][0] }), era.change.why]), { stack: true, label: "Changes" }),
      stale.length > 0 && h("div", {}, h("h3", { text: "Not measured since a change" }), table([{ name: "Arm" }, { name: "Changed since", long: true }, { name: "Last measured" }],
        stale.map((one) => [name(one), from(one.changed), when(one.measured)]), { stack: true, label: "Not measured since a change" })),
    ];
  }

  // --- A run.

  // Where a phase goes. Five groups: eleven colours would tell nobody anything.
  const GROUP = { generation: "model", waiting: "wait", build: "build", tools: "tool", mcp: "tool", hooks: "tool" };
  const group = (phase) => GROUP[phase] || "rest";
  const FILL = { model: "f1", wait: "f1s", build: "f2", tool: "f3", rest: "f0" };
  const NAMES = { model: "The model writes", wait: "Waiting for the model", build: "Build or test", tool: "Tools, MCP, hooks", rest: "Checks, permissions, retries and the rest" };
  const HATCH = { wait: "M0 6L6 0", build: "M0 0L6 6", tool: "M3 0V6", rest: "M0 3H6" };
  const word = (metric) => metric.replace(/^phase_/, "").replace(/_ms$/, "");
  const who = (one) => (one === "main" ? "main" : one === "unsaid" ? "nobody says whose" : one.agent);
  const laneName = (lane) => (lane.agent_type ? lane.agent_type + " " : "") + who(lane.who);

  function hatches() {
    return s("defs", {}, Object.entries(HATCH).map(([name, d]) =>
      s("pattern", { id: "hatch-" + name, width: 6, height: 6, patternUnits: "userSpaceOnUse" }, s("path", { class: "hatch", d }))));
  }
  function block(svg, name, x, y, w, tall) {
    const box = { x, y, width: Math.max(w > 4 ? w - 1 : w, 1), height: tall, rx: w > 8 ? 2 : 0 };
    svg.append(s("rect", { class: FILL[name], ...box }));
    if ((patterns || matchMedia("(forced-colors: active)").matches || matchMedia("print").matches) && HATCH[name]) {
      svg.append(s("rect", { fill: `url(#hatch-${name})`, ...box }));
    }
  }

  function timeline(run) {
    const view = run.view;
    if (!view || view.length_ms <= 0) return [];
    const some = 24, all = chosen.lanes === "all";
    const lanes = all ? view.lanes : view.lanes.slice(0, some);
    const figure = h("figure", {}, h("figcaption", {}, heading("h3", "Timeline by agent",
      `The black line below an agent is the critical path: what the end was waiting for. ${view.path_estimated ? "It is an estimate: " + view.path_estimated : ""}`)));
    figure.append(h("div", { class: "legend" }, Object.keys(NAMES).map((name) => {
      const svg = s("svg", { width: 16, height: 12 });
      block(svg, name, 0, 1, 16, 10);
      return h("span", {}, svg, NAMES[name]);
    }), h("span", {}, s("svg", { width: 16, height: 12 }, s("rect", { class: "path", y: 5, width: 16, height: 3 })), "Critical path")));
    figure.append(chart((wide) => {
      const narrow = wide < 620, left = narrow ? 4 : 160, right = wide - 8;
      const label = narrow ? 15 : 0, row = 30 + label, top = 44 + label;
      const x = (ms) => left + (Math.max(0, Math.min(ms, view.length_ms)) / view.length_ms) * (right - left);
      const tall = top + lanes.length * row;
      const svg = s("svg", { class: "chart", height: tall + 22, width: wide }, hatches());
      axisX(svg, x, 0, view.length_ms, "ms", 6, tall, right - left);
      const items = [], starts = [];
      const write = (text, y) => svg.append(s("text", { class: "ink", x: narrow ? left : 0, y: narrow ? y + 11 : y + 14, text: cut(text, narrow ? wide - 8 : 150) }));
      write("Critical path", 6);
      starts.push(0);
      const owner = new Map(view.lanes.map((lane) => [who(lane.who), laneName(lane)]));
      for (const step of view.path) {
        const [from, to] = [x(step.begin_ms), x(step.end_ms)], y = 6 + label;
        block(svg, group(step.phase), from, y, to - from, 20);
        const text = word("phase_" + step.phase + "_ms");
        if (to - from > text.length * 7 + 12 && group(step.phase) !== "wait") svg.append(s("text", { class: "in", x: from + 6, y: y + 14, text }));
        items.push({ x: from, y, w: to - from, h: 20, lines: [time(step.end_ms - step.begin_ms), step.phase, owner.get(who(step.who)), `from ${time(step.begin_ms)}`, "on the critical path"] });
      }
      lanes.forEach((lane, n) => {
        const y = top + n * row + label;
        // If there is no room for both, its name says more than its type.
        const type = lane.agent_type || "", id = who(lane.who), room = (narrow ? wide - 8 : 150) / 6.8;
        write(type.length + id.length + 1 <= room ? laneName(lane) : `${type.slice(0, Math.max(0, Math.floor(room - id.length - 3)))}… ${id}`, y - label);
        svg.append(s("rect", { class: "life", x: x(lane.begin_ms), y, width: Math.max(1, x(lane.end_ms) - x(lane.begin_ms)), height: 19, rx: 2 }));
        starts.push(items.length);
        for (const piece of lane.pieces) {
          // A request is drawn with its wait on top, and what hides inside of a use of a tool is smaller.
          const [from, to] = [x(piece.begin_ms), x(piece.end_ms)], name = piece.kind === "queue" ? "rest" : group(piece.phase);
          const model = name === "model" || name === "wait";
          const [at, high] = model ? [y, 10] : [y + 11, 8];
          block(svg, name, from, at, to - from, high);
          items.push({ x: from, y: at, w: Math.max(to - from, 1), h: high, lines: [time(piece.end_ms - piece.begin_ms) + (piece.sure ? "" : ", estimated"),
            piece.name || piece.kind, `${piece.kind}: ${piece.phase}${piece.ok === false ? ", it failed" : ""}${ended(piece)}`, laneName(lane), `from ${time(piece.begin_ms)}`] });
        }
        for (const step of view.path) {
          if (who(step.who) === who(lane.who)) {
            svg.append(s("rect", { class: "path", x: x(step.begin_ms), y: y + 21, width: Math.max(1, x(step.end_ms) - x(step.begin_ms)), height: 3 }));
          }
        }
      });
      starts.push(items.length);
      // Up and down go to the same moment of another agent.
      const down = (at, by) => {
        const lane = starts.findLastIndex((start) => start <= at), next = Math.max(0, Math.min(starts.length - 2, lane + by));
        let best = Math.min(starts[next], items.length - 1);
        for (let n = starts[next]; n < starts[next + 1]; n++) if (Math.abs(items[n].x - items[at].x) < Math.abs(items[best].x - items[at].x)) best = n;
        return best;
      };
      return alive(svg, "timeline", items, { near: 3, down, label: "Timeline by agent" });
    }));
    if (view.lanes.length > some) {
      figure.append(h("button", { type: "button", id: "lanes", onclick: () => choose({ lanes: all ? "" : "all" }),
        text: all ? "Show fewer agents" : `Show all ${view.lanes.length} agents` }));
    }
    if (view.left_out) figure.append(h("p", { class: "quiet", text: `${view.left_out} short pieces are not drawn.` }));
    figure.append(details("steps", "The critical path and the agents as tables", () => h("div", {},
      table([{ name: "From", n: true }, { name: "Time", n: true }, { name: "Phase" }, { name: "Agent" }],
        view.path.slice(0, 400).map((step) => [time(step.begin_ms), time(step.end_ms - step.begin_ms), step.phase, owner(view, step.who)]), { label: "Critical path" }),
      view.path.length > 400 && h("p", { class: "quiet", text: `And ${view.path.length - 400} steps more: cc-report run ${run.run_id} --json has all of them.` }),
      table([{ name: "Agent" }, { name: "Launched by" }, { name: "Began", n: true }, { name: "Lived", n: true }, { name: "Pieces", n: true }],
        view.lanes.map((lane) => [laneName(lane), lane.parent ? who(lane.parent) : "", time(lane.begin_ms), time(lane.end_ms - lane.begin_ms), lane.pieces.length]), { label: "Agents" }))));
    return [figure];
  }
  const owner = (view, one) => { const lane = view.lanes.find((lane) => who(lane.who) === who(one)); return lane ? laneName(lane) : who(one); };

  // What each agent did, the main one first and then the longest lives. Beyond some, only for who asks.
  function agents(run) {
    const found = run.agents;
    if (!found || !found.rows.length) return [];
    const some = 12, all = chosen.agents === "all", rows = all ? found.rows : found.rows.slice(0, some);
    const cell = (metric, value) => h("span", { title: how(value), text: observed(metric, value) });
    const more = found.rows.length + found.left_out - rows.length;
    return h("div", { class: "people" },
      heading("h3", "What each agent did", "The main one, and then the longest lives. What an agent does can go on at once, so its times do not add up to its life."),
      table([{ name: "Agent" }, { name: "Launched by" }, { name: "Runs as" }, { name: "Lived", n: true }, { name: "Tool calls", n: true }, { name: "Tools", n: true }, { name: "Waiting", n: true },
        { name: "Generating", n: true }, { name: "Tokens written", n: true }, { name: "Tokens/s, writing", n: true }],
      rows.map((one) => [one.name, one.parent || "", one.runs === "process" ? "own process" : "native agent", cell("life_ms", one.life_ms), cell("tool_calls", one.tool_calls), cell("tools_ms", one.tools_ms),
        cell("waiting_ms", one.waiting_ms), cell("generating_ms", one.generating_ms), cell("output_tokens", one.output_tokens), cell("tps_active", one.tps_active)]),
      { pin: true, label: "What each agent did" }),
      more > 0 && h("p", { class: "quiet", text: `${more} that lived less ${more === 1 ? "is" : "are"} not here.` }),
      found.rows.length > some && h("button", { type: "button", id: "agents", onclick: () => choose({ agents: all ? "" : "all" }),
        text: all ? "Show fewer" : `Show ${found.rows.length} agents` }));
  }

  function phases(run) {
    const found = run.phases;
    if (!found || !found.parts.length) return [];
    const seconds = (ms) => (ms < 1000 ? ms.toFixed(1) + " ms" : (ms / 1000).toFixed(1) + " s");
    const figure = h("figure", {}, h("figcaption", {}, heading("h3", "Where the time went",
      `Along the critical path. The parts add up to ${seconds(found.total_ms)}.${found.estimated ? " It is an estimate: " + found.estimated : ""}`)));
    figure.append(chart((wide) => {
      const row = 28, left = 88, right = wide - 118, longest = found.parts[0][1];
      const svg = s("svg", { class: "chart", height: found.parts.length * row + 4, width: wide });
      const items = found.parts.map(([name, ms], n) => {
        const y = n * row + 2, w = Math.max(1, (ms / longest) * (right - left)), r = Math.min(4, w);
        svg.append(s("text", { class: "ink", x: 0, y: y + 14, text: cut(word(name), 86) }),
          s("path", { class: "f1", d: `M${left} ${y}h${w - r}a${r} ${r} 0 0 1 ${r} ${r}v${18 - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${r - w}z` }),
          s("text", { class: "ink", x: left + w + 8, y: y + 14 }, seconds(ms), s("tspan", { fill: "var(--ink-2)", text: "  " + percent(ms / found.total_ms) })));
        return { x: left, y, w, h: 18, lines: [seconds(ms), word(name), percent(ms / found.total_ms) + " of the whole"] };
      });
      svg.append(s("line", { class: "axis", x1: left, x2: left, y1: 0, y2: found.parts.length * row }));
      return alive(svg, "phases", items, { near: 10, label: "Where the time went" });
    }));
    figure.append(details("phases", "As a table", () => table([{ name: "Phase" }, { name: "Time", n: true }, { name: "Of the whole", n: true }],
      [...found.parts.map(([name, ms]) => [word(name), seconds(ms), percent(ms / found.total_ms)]), ["all", seconds(found.total_ms), "100%"]], { label: "Phases" })));
    return [figure];
  }

  function line(key, name, metric, points, length, most) {
    const values = points.map((point) => point[1]);
    const peak = Math.max(...values), top = most ?? (peak > 0 ? peak * 1.1 : 1);
    const figure = h("figure", {}, h("figcaption", {}, h("h3", { text: name }),
      h("p", { class: "quiet", text: `at most ${number(metric, peak)}, at the end ${number(metric, values.at(-1))}` })));
    figure.append(chart((wide) => {
      const left = 52, tall = 92, x = (ms) => left + (ms / length) * (wide - left - 8), y = (value) => 6 + (1 - value / top) * tall;
      const svg = s("svg", { class: "chart", height: tall + 26, width: wide });
      for (const at of peak > 0 || most ? ticks(0, top, metric, 3) : [0]) {
        svg.append(s("line", { class: "grid", x1: left, x2: wide - 8, y1: y(at), y2: y(at) }),
          s("text", { x: left - 6, y: y(at) + 4, "text-anchor": "end", text: number(metric, at) }));
      }
      svg.append(s("text", { x: left, y: tall + 22, text: "0" }), s("text", { x: wide - 8, y: tall + 22, "text-anchor": "end", text: time(length) }));
      const path = points.map(([ms, value], n) => `${n ? "L" : "M"}${x(ms).toFixed(1)} ${y(value).toFixed(1)}`).join("");
      svg.append(s("path", { class: "wash", d: `${path}L${x(points.at(-1)[0]).toFixed(1)} ${y(0)}L${x(points[0][0]).toFixed(1)} ${y(0)}z` }), s("path", { class: "line", d: path }));
      const items = points.map(([ms, value]) => ({ x: x(ms), y: y(value), w: 0, h: 0, lines: [number(metric, value), name, "at " + time(ms)] }));
      return alive(svg, "line-" + key, items, { near: Infinity, hair: [6, 6 + tall], label: name });
    }));
    figure.append(details("line-" + key, "As a table", () => {
      const step = Math.ceil(points.length / 100);
      return table([{ name: "At", n: true }, { name, n: true }], points.filter((_, n) => n % step === 0).map(([ms, value]) => [time(ms), number(metric, value)]), { label: name });
    }));
    return figure;
  }

  // What a command ended with, if it is one. Of those that went well nobody says it, and that is no news.
  const ended = (piece) => {
    const code = valueOf(piece.exit_code);
    if (code !== undefined) return ` with return code ${code}${"estimated" in piece.exit_code ? ", as Claude Code tells it" : ""}`;
    return piece.exit_code && piece.ok === false ? ", and nobody says with which return code" : "";
  };

  function series(run) {
    const view = run.view;
    if (!view || view.length_ms <= 0) return [];
    const found = view.series, length = view.length_ms, step = (list) => list.map((value, n) => [Math.min((n + 0.5) * found.step_ms, length), value]);
    const words = (field, all) => found.host.filter((point) => all.includes(point[field])).map((point) => [point.at_ms, all.indexOf(point[field])]);
    const host = (field) => found.host.filter((point) => point[field] !== null && point[field] !== undefined).map((point) => [point.at_ms, point[field]]);
    const all = [
      ["agents", "Subagents alive", "agents", step(found.agents)], ["tokens", "Tokens written, all agents", "tps", valueOf(found.tokens_per_s) ? step(valueOf(found.tokens_per_s)) : []],
      ["cpu", "Processors busy", "cpu_ratio", host("cpu"), 1], ["gpu", "Graphics processor busy", "gpu_ratio", host("gpu"), 1],
      ["memory", "Memory used", "memory_used_bytes", host("memory_used_bytes")], ["swap", "Swap used", "swap_used_bytes", host("swap_used_bytes")],
      ["pressure", "Memory pressure", "memory_pressure_worst", words("memory_pressure", PRESSURE), 2], ["heat", "Heat", "thermal_worst", words("thermal", HEAT), 3],
      ["temperature", "Temperature of the processor", "temperature_c", host("temperature_c")],
      ["builds", "Builds that run", "builds", step(valueOf(run.builds?.active) ?? [])], ["queue", "Builds that wait for their turn", "builds", step(valueOf(run.builds?.waiting) ?? [])],
    ];
    const known = all.filter((one) => one[3].length > 1), nobody = all.filter((one) => one[3].length <= 1).map((one) => one[1].toLowerCase());
    return [
      ...heading("h3", "While it ran", "tokens over time are an estimate: nobody says when each one came"),
      h("div", { class: "small" }, known.map(([key, name, metric, points, most]) => line(key, name, metric, points, length, most))),
      nobody.length > 0 && h("p", { class: "quiet", text: "Nobody measured: " + nobody.join(", ") + "." }),
    ];
  }

  function tiles(run) {
    const of = (metric) => run.metrics[metric], last = (list) => (list && list.length ? list.at(-1) : undefined);
    const host = last(run.view?.series.host), known = (value) => (value === undefined || value === null ? undefined : { known: value });
    const live = run.goes_on;
    // The last value of a series, known as well as the series is.
    const newest = (o) => (!o || valueOf(o) === undefined ? o : "known" in o ? known(last(o.known)) : { estimated: { ...o.estimated, value: last(o.estimated.value) ?? 0 } });
    const level = (words, word) => known(words.includes(word) ? words.indexOf(word) : undefined);
    const overNormal = (metric) => valueOf(of(metric)) !== undefined && "over normal for " + observed(metric, of(metric)) + " of the time";
    const outcome = run.ended ? run.ended.outcome + (run.ended.why ? ": " + run.ended.why : "") : "it goes on";
    const tile = (name, metric, value, more) => h("div", {}, h("dt", { text: name }),
      h("dd", { class: valueOf(value) === undefined ? "none" : null, title: how(value), text: observed(metric, value) }), more && h("dd", { text: more }));
    const both = (a, b) => `${observed("ttft_ms", of(a))} / ${observed("ttft_ms", of(b))}`;
    return h("dl", { class: "tiles" },
      h("div", {}, h("dt", { text: "Outcome" }), h("dd", { class: outcome.length > 12 ? "none" : null, text: outcome })),
      live ? tile("So far", "ms", known(run.view?.length_ms)) : tile("Time to verified completion", "tvc_ms", of("tvc_ms")),
      live ? tile("Subagents alive now", "agents", known(last(run.view?.series.agents)), "at most " + observed("agents", of("agents_peak")))
        : tile("Subagents at once", "agents", of("agents_peak"), observed("agents", of("agents")) + " in all"),
      live ? tile("Tokens/s now", "tps", known(last(valueOf(run.view?.series.tokens_per_s)))) : tile("Tokens/s, all agents", "tps", of("tps_task"), "peak of a second " + observed("tps", of("tps_peak_1s"))),
      tile("Tokens/s, each agent", "tps", of("tps_active"), "while it writes"),
      h("div", {}, h("dt", { text: "First event, p50 / p95" }), h("dd", { class: valueOf(of("ttft_ms_p50")) === undefined ? "none" : null, text: both("ttft_ms_p50", "ttft_ms_p95") })),
      tile("Tokens read", "tokens", of("input_tokens"), "without the cache"), tile("Tokens written", "tokens", of("output_tokens")),
      tile("From the cache", "cache_share", of("cache_share"), observed("tokens", of("cache_read_tokens")) + " tokens"),
      tile("Requests", "requests", of("requests"), observed("requests", of("requests_failed")) + " failed, " + observed("requests", of("throttled")) + " over a limit"),
      tile("Processors", "cpu_ratio", live ? known(host?.cpu) : of("cpu_ratio")), tile("Graphics processor", "gpu_ratio", live ? known(host?.gpu) : of("gpu_ratio")),
      tile("Memory", "memory_used_bytes", live ? known(host?.memory_used_bytes) : of("memory_used_bytes")), tile("Swap", "swap_used_bytes", live ? known(host?.swap_used_bytes) : of("swap_used_bytes")),
      live ? tile("Memory pressure", "memory_pressure_worst", level(PRESSURE, host?.memory_pressure), "at worst " + observed("memory_pressure_worst", of("memory_pressure_worst")))
        : tile("Memory pressure, worst", "memory_pressure_worst", of("memory_pressure_worst"), overNormal("memory_pressure_ratio")),
      live ? tile("Heat", "thermal_worst", level(HEAT, host?.thermal), "at worst " + observed("thermal_worst", of("thermal_worst")))
        : tile("Heat, worst", "thermal_worst", of("thermal_worst"), overNormal("thermal_ratio")),
      tile(live ? "Builds now" : "Builds at once", "builds", live ? newest(run.builds?.active) : run.builds?.peak, "waited " + observed("queue_ms", of("queue_ms"))),
      tile("Cost", "cost_usd", of("cost_usd")));
  }

  function metricsTables(run) {
    const all = Object.entries(run.metrics).sort(([a], [b]) => (a < b ? -1 : 1));
    const known = all.filter(([, value]) => valueOf(value) !== undefined), unknown = all.filter(([, value]) => valueOf(value) === undefined);
    return [
      details("metrics", `Every metric: ${known.length} known`, () => table([{ name: "Metric" }, { name: "Value", n: true }, { name: "How we know", long: true }],
        known.map(([name, value]) => [name, observed(name, value), how(value)]), { label: "Metrics" })),
      unknown.length > 0 && details("unknown", `What nobody knows, and why: ${unknown.length}`, () => table([{ name: "Metric" }, { name: "Why", long: true }],
        unknown.map(([name, value]) => [name, how(value)]), { label: "Unknown metrics" })),
    ];
  }

  // Which run to look at: the one that somebody chose, one that goes on, or the newest that has a timeline here.
  function runToSee() {
    const live = data.now, all = allRuns();
    if (chosen.run && (live.some((run) => run.run_id === chosen.run) || all.some((run) => run.run_id === chosen.run))) return chosen.run;
    if (live.length) return live[0].run_id;
    const mine = experiment()?.results.length ? experiment().results : all;
    const sorted = mine.slice().sort((a, b) => (a.at < b.at ? 1 : -1));
    return (sorted.find((run) => reports.get(run.run_id)?.view) || sorted.find((run) => run.outcome === "accepted") || sorted[0])?.run_id;
  }
  let asked = "";
  function ask(id) {
    if (asked === id || !data.live) return;
    asked = id;
    fetch("/api/run/" + encodeURIComponent(id)).then((answer) => (answer.ok ? answer.json() : Promise.reject(new Error(String(answer.status)))))
      .then((run) => { reports.set(id, run); }, (problem) => { reports.set(id, { missing: String(problem.message) }); })
      .finally(() => { asked = ""; draw(); });
  }
  function theRun() {
    const id = runToSee();
    if (!id) return [];
    const live = data.now.find((run) => run.run_id === id), run = live || reports.get(id);
    const all = allRuns(), names = data.now.map((one) => [one.run_id, `${one.run_id}, it goes on`])
      .concat(all.slice().sort((a, b) => (a.at < b.at ? 1 : -1)).slice(0, 500).map((one) => [one.run_id, `${one.run_id}, ${one.outcome}`]));
    if (!names.some(([name]) => name === id)) names.unshift([id, id]);
    const pick = h("label", { class: "pick" }, "Run", h("select", { id: "pick-run", onchange: (event) => choose({ run: event.target.value }) },
      names.map(([name, text]) => h("option", { value: name, selected: name === id, text }))));
    const title = [...heading("h2", live ? "A run that goes on" : "A run"), pick];
    if (!run) {
      ask(id);
      const row = all.find((one) => one.run_id === id);
      const why = data.live ? "Reading it…" : "This file only has the numbers of this run. It was made with the timelines of newer ones.";
      return [...title, h("p", { class: "quiet", text: why }), row && table([{ name: "Metric" }, { name: "Value", n: true }],
        Object.entries(row.values).map(([name, value]) => [name, number(name, value)]), { label: "Metrics" })];
    }
    if (run.missing) return [...title, h("p", { class: "card", text: `The server could not read it: ${run.missing}` })];
    const about = [run.experiment, run.arm, run.task, when(run.started), run.environment?.os, run.environment?.claude?.version && "Claude Code " + run.environment.claude.version,
      run.environment?.claude?.model].filter(Boolean).join(" · ");
    return [...title, h("p", { class: "quiet", text: about }), tiles(run), timeline(run), agents(run), phases(run), series(run),
      run.notes.length > 0 && h("ul", { class: "notes" }, run.notes.map((text) => h("li", { text }))), metricsTables(run)];
  }

  function otherRuns(here) {
    if (!here.runs.length) return [];
    const metric = here.runs.some((run) => "tvc_ms" in run.values) ? "tvc_ms" : "wall_ms";
    return [details("others", `Runs of no experiment: ${here.runs.length}`, () => table([{ name: "Run" }, { name: "Arm" }, { name: "Task" }, { name: "Began" }, { name: "Outcome" }, { name: metric, n: true }],
      here.runs.map((run) => ({ on: run.run_id === chosen.run, cells: [runButton(run.run_id), run.arm, run.task, when(run.at), run.outcome, number(metric, run.values[metric])] })), { label: "Runs of no experiment" }))];
  }

  // --- The whole page.

  function controls() {
    const here = section(), report = experiment();
    const metrics = report ? [...new Set([report.metric, ...report.results.flatMap((run) => Object.keys(run.values))])] : [];
    return [
      here && h("fieldset", {}, h("legend", { text: "Where the numbers come from" }), h("div", { class: "tabs" }, data.datasets.map((one) =>
        h("button", { type: "button", id: "from-" + one.dataset, "aria-pressed": String(one === here),
          onclick: () => choose({ dataset: one.dataset, experiment: "", run: "", arm: "", metric: "" }),
          text: { real: "Real", simulated: "Simulated", demo: "Demo, invented" }[one.dataset] })))),
      report && h("label", {}, "Experiment", h("select", { id: "experiment", onchange: (event) => choose({ experiment: event.target.value, arm: "", run: "", metric: "" }) },
        here.experiments.map((one) => h("option", { value: one.id, selected: one === report, text: one.title ? `${one.id}: ${one.title}` : one.id })))),
      report && h("label", {}, "Metric", h("select", { id: "metric", onchange: (event) => choose({ metric: event.target.value }) },
        metrics.map((name) => h("option", { value: name, selected: name === metricOf(report), text: name })))),
      h("div", { class: "end" },
        h("button", { type: "button", id: "patterns", "aria-pressed": String(patterns), text: "Patterns",
          onclick: () => { patterns = !patterns; kept("cc-lab-patterns", patterns ? "yes" : "no"); draw(); } }),
        h("button", { type: "button", id: "theme", text: isDark() ? "Light" : "Dark", onclick: () => {
          theme = isDark() ? "light" : "dark";
          document.documentElement.dataset.theme = theme;
          kept("cc-lab-theme", theme);
          draw();
        } })),
    ];
  }

  // Only what has changed is made again, so nobody loses their place while a run goes on.
  function paint(id, reason, make, into = $("main")) {
    const now = JSON.stringify(reason);
    let node = $(id);
    if (node && drawn.get(id) === now) return;
    if (!node) { node = h("section", { id }); into.append(node); }
    const focused = node.contains(document.activeElement) ? document.activeElement.id : "";
    drawn.set(id, now);
    node.replaceChildren(...make().flat(Infinity).filter(Boolean));
    while (toDraw.length) toDraw.shift()();
    if (focused && $(focused)) { $(focused).focus({ preventScroll: true }); $(focused).tell?.(); }
  }

  function draw() {
    const here = section(), report = experiment(), look = [innerWidth, patterns, isDark()], id = runToSee();
    const warning = here?.warning;
    if (warning) $("banner").replaceChildren(h("div", { class: "banner", role: "note", text: warning })); else $("banner").replaceChildren();
    document.title = (invented() ? `[${invented()}] ` : "") + "Extreme Performance Lab";
    paint("controls", [chosen, look, data.datasets.map((one) => [one.dataset, one.experiments.map((e) => [e.id, e.metric, e.results.length])])], controls);
    if (!here && !data.now.length) {
      paint("empty", [], () => [h("div", { class: "card" }, h("h2", { text: "Nobody has measured anything yet" }),
        h("p", { text: "Run an experiment with cc-bench, or see what this page looks like with invented numbers: cc-report demo" }))]);
      return;
    }
    $("empty")?.remove();
    drawn.delete("empty");
    const live = data.now.some((run) => run.run_id === id);
    const run = () => paint("run", [id, look, chosen.lanes, chosen.agents, data.now.find((one) => one.run_id === id), reports.has(id), here?.dataset], theRun);
    if (here) {
      paint("answer", [report, chosen.arm, here.dataset], () => (report ? answer(report) : []));
      paint("scores", [here.scoreboard, report?.id], () => scoreboard(here));
      paint("charts", [report, chosen, look], () => (report ? [h("div", { class: "cards" }, distribution(report), taskByTask(report)), overTime(report), everyRun(report)] : []));
      paint("changes", [here.regressions, here.dataset], () => changes(here));
    }
    run();
    if (here) paint("others", [here.runs, here.dataset, chosen.run], () => otherRuns(here));
    // What goes on now is what somebody opened the page for.
    if (live && $("main").firstElementChild !== $("run")) $("main").prepend($("run"));
    if (data.notes.length) paint("notes", data.notes, () => [h("h2", { text: "What could not be read" }), h("ul", { class: "notes" }, data.notes.map((text) => h("li", { text })))]);
  }

  // --- What is new.

  function status(text) {
    const where = data.site ? data.site + ". " : "";
    $("status").textContent = where + (text || (data.live ? `Live, as of ${when(data.made)}` : `A copy of ${when(data.made)}`) + (data.now.length ? `. Going on now: ${data.now.length}` : ""));
  }
  let waiting = false;
  async function refresh() {
    // Nobody wants a list to close while they choose.
    if (document.activeElement?.tagName === "SELECT") {
      if (!waiting) { waiting = true; document.activeElement.addEventListener("blur", () => { waiting = false; refresh(); }, { once: true }); }
      return;
    }
    const answer = await fetch("/api/data");
    if (!answer.ok) throw new Error(String(answer.status));
    const before = new Set(data.now.map((run) => run.run_id));
    data = await answer.json();
    // One that has ended has more to say now.
    for (const id of before) if (!data.now.some((run) => run.run_id === id)) reports.delete(id);
    status();
    draw();
  }
  if (data.live) {
    const events = new EventSource("/api/events");
    events.addEventListener("changed", (event) => {
      $("main").classList.remove("old");
      if (event.data !== String(data.version)) refresh().catch(() => status("The last numbers could not be read"));
    });
    events.addEventListener("error", () => { status("The server has stopped, so this is what it said last"); $("main").classList.add("old"); });
    events.addEventListener("open", () => { $("main").classList.remove("old"); status(); });
  }
  let later;
  addEventListener("resize", () => { clearTimeout(later); later = setTimeout(draw, 120); });
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", draw);
  addEventListener("scroll", hide, { passive: true });
  addEventListener("beforeprint", () => { drawn.clear(); draw(); });
  // For the tests, and for whoever is curious.
  window.ccLab = { number, data: () => data };
  status();
  draw();
  document.documentElement.dataset.ready = "yes";
})();
