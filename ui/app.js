// Belvedere screens. Talks to the Rust side through Tauri commands.
const tauri = window.__TAURI__;
const call = (cmd, args) => tauri.core.invoke(cmd, args);
let state = { rules: [], settings: {}, activity: [], paused: false };

const $ = (s, el = document) => el.querySelector(s);
const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

function toast(msg) {
  const t = $("#toast");
  t.textContent = msg;
  t.classList.add("show");
  clearTimeout(toast.t);
  toast.t = setTimeout(() => t.classList.remove("show"), 3500);
}

async function refresh() {
  state = await call("get_state");
  $("#status").textContent = state.paused ? "Paused" : "Running";
  renderRules();
  renderActivity();
  renderSettings();
}

// ---------- navigation ----------
document.querySelectorAll(".nav").forEach((b) =>
  b.addEventListener("click", () => {
    document.querySelectorAll(".nav").forEach((x) => x.classList.toggle("active", x === b));
    for (const v of ["rules", "activity", "settings"]) $("#view-" + v).hidden = v !== b.dataset.view;
    refresh();
  })
);

// ---------- describing a rule in plain words ----------
const TEXT_OPS = {
  is: "is", is_not: "is not", contains: "contains", does_not_contain: "does not contain",
  contains_one_of: "contains one of", is_one_of: "is one of", is_not_one_of: "is not one of", regex: "matches pattern",
};
const NUM_OPS = { is: "is", is_not: "is not", greater_than: "is more than", greater_or_equal: "is at least", less_than: "is less than", less_or_equal: "is at most" };
const DATE_OPS = { in_the_last: "is within the last", not_in_the_last: "is older than" };
const UNIT_LABEL = { seconds: "seconds", minutes: "minutes", hours: "hours", days: "days", weeks: "weeks", bytes: "bytes", kb: "KB", mb: "MB" };

function condText(c) {
  if (c.kind === "text") {
    const v = c.test.value;
    return `${c.subject === "name" ? "name" : "extension"} ${TEXT_OPS[c.test.op]} "${Array.isArray(v) ? v.join(", ") : v}"`;
  }
  if (c.kind === "size") return `size ${NUM_OPS[c.test]} ${c.value} ${UNIT_LABEL[c.unit]}`;
  const what = c.kind === "modified" ? "date modified" : "date created";
  return `${what} ${DATE_OPS[c.test]} ${c.amount} ${UNIT_LABEL[c.unit]}`;
}
function actionText(a) {
  switch (a.kind) {
    case "move": return `move it to "${a.destination}"`;
    case "copy": return `copy it to "${a.destination}"`;
    case "rename": return `rename it to "${a.template}"`;
    case "recycle": return "send it to the Recycle Bin";
    case "delete_permanently": return "delete it permanently";
  }
  return a.kind;
}
function ruleText(r) {
  const joiner = r.match_mode === "any" ? " or " : " and ";
  return `In ${r.folder}${r.recursive ? " (and subfolders)" : ""}: if ${r.conditions.map(condText).join(joiner)}, ${actionText(r.action)}.`;
}

// ---------- Rules screen ----------
function renderRules() {
  const el = $("#view-rules");
  el.innerHTML = `
    <h2>Rules</h2>
    <p class="sub">Each rule watches one folder. New rules start switched off. Preview first, then switch on.</p>
    <div class="bar">
      <button class="btn primary" id="add-rule">Add rule</button>
      <button class="btn" id="run-now">Run all rules now</button>
    </div>
    <div id="rule-list"></div>`;
  const list = $("#rule-list", el);
  if (!state.rules.length) {
    list.innerHTML = `<div class="empty">No rules yet.<br>Select "Add rule" to make your first one.</div>`;
  }
  for (const e of state.rules) {
    const card = document.createElement("div");
    card.className = "card";
    card.innerHTML = `
      <label class="switch" title="Switch rule on or off"><input type="checkbox" ${e.enabled ? "checked" : ""} aria-label="Rule on"><span></span></label>
      <div class="grow"><div class="title">${esc(e.name)}</div><div class="desc">${esc(ruleText(e))}</div></div>
      <button class="btn small edit">Edit</button>
      <button class="btn small danger del">Remove</button>`;
    $("input", card).addEventListener("change", async (ev) => {
      try { await call("set_rule_enabled", { id: e.id, enabled: ev.target.checked }); toast(ev.target.checked ? "Rule is on." : "Rule is off."); }
      catch (err) { toast(err); }
      refresh();
    });
    $(".edit", card).addEventListener("click", () => openEditor(e));
    $(".del", card).addEventListener("click", async () => {
      if (!confirm(`Remove the rule "${e.name}"? Files are not touched.`)) return;
      await call("delete_rule", { id: e.id });
      toast("Rule removed.");
      refresh();
    });
    list.append(card);
  }
  $("#add-rule", el).addEventListener("click", () => openEditor(null));
  $("#run-now", el).addEventListener("click", async () => {
    const n = await call("run_now");
    toast(n ? `Handled ${n} file${n === 1 ? "" : "s"}. See Activity.` : "Nothing to do.");
    refresh();
  });
}

// ---------- Rule editor ----------
function blankRule() {
  return {
    id: "", name: "", folder: "", enabled: false, recursive: false, match_mode: "all",
    conditions: [{ kind: "text", subject: "extension", test: { op: "is", value: "" } }],
    action: { kind: "move", destination: "" },
  };
}

function condRow(c) {
  const row = document.createElement("div");
  row.className = "cond";
  const field = c.kind === "text" ? c.subject : c.kind; // name, extension, size, modified, created
  row.innerHTML = `
    <select class="f" aria-label="What to test">
      <option value="name">Name</option><option value="extension">Extension</option>
      <option value="size">Size</option><option value="modified">Date modified</option><option value="created">Date created</option>
    </select>
    <select class="op" aria-label="Test"></select>
    <span class="vals"></span>
    <button class="btn small danger rm" type="button" aria-label="Remove condition">Remove</button>`;
  $(".f", row).value = field;
  const build = () => {
    const f = $(".f", row).value;
    const ops = f === "name" || f === "extension" ? TEXT_OPS : f === "size" ? NUM_OPS : DATE_OPS;
    const keep = $(".op", row).value;
    $(".op", row).innerHTML = Object.entries(ops).map(([k, v]) => `<option value="${k}">${v}</option>`).join("");
    if (keep in ops) $(".op", row).value = keep;
    const op = $(".op", row).value;
    const vals = $(".vals", row);
    if (f === "name" || f === "extension") {
      vals.innerHTML = `<input type="text" class="v" placeholder="${f === "extension" ? "pdf" : "text"}" aria-label="Value">${["contains_one_of", "is_one_of", "is_not_one_of"].includes(op) ? " <small>(separate with commas)</small>" : ""}`;
    } else if (f === "size") {
      vals.innerHTML = `<input type="number" class="v" min="0" step="any" style="width:6rem" aria-label="Size"> <select class="u" aria-label="Unit"><option value="kb">KB</option><option value="mb">MB</option><option value="bytes">bytes</option></select>`;
    } else {
      vals.innerHTML = `<input type="number" class="v" min="0" step="1" style="width:6rem" aria-label="Amount"> <select class="u" aria-label="Unit"><option>days</option><option>hours</option><option>minutes</option><option>weeks</option><option>seconds</option></select>`;
    }
  };
  build();
  // fill from existing condition
  if (c.kind === "text") {
    $(".op", row).value = c.test.op;
    build();
    $(".v", row).value = Array.isArray(c.test.value) ? c.test.value.join(", ") : c.test.value;
  } else if (c.kind === "size") {
    $(".op", row).value = c.test; build(); $(".v", row).value = c.value; $(".u", row).value = c.unit;
  } else {
    $(".op", row).value = c.test; build(); $(".v", row).value = c.amount; $(".u", row).value = c.unit;
  }
  $(".f", row).addEventListener("change", build);
  $(".op", row).addEventListener("change", build);
  $(".rm", row).addEventListener("click", () => row.remove());
  return row;
}

function readCond(row) {
  const f = $(".f", row).value, op = $(".op", row).value, v = $(".v", row).value;
  if (f === "name" || f === "extension") {
    const list = ["contains_one_of", "is_one_of", "is_not_one_of"].includes(op);
    const clean = (s) => (f === "extension" ? s.trim().replace(/^\./, "") : s.trim());
    const value = list ? v.split(",").map(clean).filter(Boolean) : clean(v);
    return { kind: "text", subject: f, test: { op, value } };
  }
  if (f === "size") return { kind: "size", test: op, value: parseFloat(v) || 0, unit: $(".u", row).value };
  return { kind: f, test: op, amount: parseInt(v, 10) || 0, unit: $(".u", row).value };
}

function openEditor(entry) {
  const e = JSON.parse(JSON.stringify(entry || blankRule()));
  const dlg = $("#editor");
  dlg.innerHTML = `
  <form class="dlg" method="dialog">
    <h3>${entry ? "Edit rule" : "Add rule"}</h3>
    <label class="field">Name<input type="text" class="wide" id="r-name" placeholder="PDF files to PDF folder"></label>
    <label class="field">Watch this folder
      <span class="row"><input type="text" class="wide" id="r-folder" style="flex:1" placeholder="C:\\Users\\you\\Downloads"><button class="btn" type="button" id="r-browse">Browse</button></span>
    </label>
    <label class="row"><input type="checkbox" id="r-rec"> Include subfolders</label>
    <fieldset>
      <legend>If</legend>
      <div class="row"><select id="r-mode" aria-label="Match mode"><option value="all">all of these are true</option><option value="any">any of these is true</option></select></div>
      <div id="r-conds"></div>
      <div><button class="btn small" type="button" id="r-addcond">Add condition</button></div>
    </fieldset>
    <fieldset>
      <legend>Then</legend>
      <div class="row">
        <select id="a-kind" aria-label="Action">
          <option value="move">Move the file to</option><option value="copy">Copy the file to</option><option value="rename">Rename the file to</option>
          <option value="recycle">Send the file to the Recycle Bin</option><option value="delete_permanently">Delete the file permanently</option>
        </select>
        <input type="text" id="a-val" style="flex:1" aria-label="Destination or name">
        <button class="btn small" type="button" id="a-browse">Browse</button>
      </div>
      <small id="a-help"></small>
      <div class="warn" id="a-warn" hidden>Permanent delete cannot be undone. Use the Recycle Bin unless you are sure.</div>
    </fieldset>
    <div>
      <button class="btn" type="button" id="r-preview">Preview: which files match now?</button>
      <div class="preview" id="r-prev" hidden></div>
    </div>
    <div class="err" id="r-err" role="alert"></div>
    <div class="actions"><button class="btn" value="cancel" formnovalidate>Cancel</button><button class="btn primary" type="button" id="r-save">Save rule</button></div>
  </form>`;
  $("#r-name").value = e.name; $("#r-folder").value = e.folder; $("#r-rec").checked = e.recursive; $("#r-mode").value = e.match_mode;
  const conds = $("#r-conds");
  e.conditions.forEach((c) => conds.append(condRow(c)));
  $("#r-addcond").addEventListener("click", () => conds.append(condRow({ kind: "text", subject: "name", test: { op: "contains", value: "" } })));

  const a = e.action;
  $("#a-kind").value = a.kind;
  $("#a-val").value = a.kind === "rename" ? a.template : a.destination || "";
  const syncAction = () => {
    const k = $("#a-kind").value;
    const needs = ["move", "copy", "rename"].includes(k);
    $("#a-val").hidden = !needs;
    $("#a-browse").hidden = !(k === "move" || k === "copy");
    $("#a-warn").hidden = k !== "delete_permanently";
    $("#a-help").textContent = k === "rename" ? "Tokens: [filename] [fullname] [ext] [YYYY] [MM] [DD]" :
      needs ? "A name like PDF means a subfolder of the watched folder. A full path like D:\\Archive also works. Missing folders are created." : "";
  };
  $("#a-kind").addEventListener("change", syncAction);
  syncAction();

  const browse = async (target) => {
    try {
      const picked = await tauri.dialog.open({ directory: true, multiple: false });
      if (picked) $(target).value = picked;
    } catch (err) { toast(String(err)); }
  };
  $("#r-browse").addEventListener("click", () => browse("#r-folder"));
  $("#a-browse").addEventListener("click", () => browse("#a-val"));

  const collect = () => {
    const kind = $("#a-kind").value, val = $("#a-val").value.trim();
    const action = kind === "rename" ? { kind, template: val } : ["move", "copy"].includes(kind) ? { kind, destination: val } : { kind };
    return {
      id: e.id, name: $("#r-name").value.trim(), folder: $("#r-folder").value.trim(), enabled: e.enabled,
      recursive: $("#r-rec").checked, match_mode: $("#r-mode").value,
      conditions: [...conds.children].map(readCond), action,
    };
  };
  $("#r-preview").addEventListener("click", async () => {
    const box = $("#r-prev"); box.hidden = false; box.textContent = "Checking...";
    try {
      const items = await call("preview_rule", { entry: collect() });
      box.innerHTML = items.length
        ? `<strong>${items.length} file${items.length === 1 ? "" : "s"} would be handled (nothing is changed):</strong>` +
          items.map((i) => `<div>${esc(i.file)}<br><small>${esc(i.what)}${i.target ? " to " + esc(i.target) : ""}</small></div>`).join("")
        : "No files match right now.";
    } catch (err) { box.innerHTML = `<span class="err">${esc(err)}</span>`; }
  });
  $("#r-save").addEventListener("click", async () => {
    try {
      await call("save_rule", { entry: collect() });
      dlg.close();
      toast(entry ? "Rule saved." : "Rule added. It is switched off. Preview it, then switch it on.");
      refresh();
    } catch (err) { $("#r-err").textContent = String(err); }
  });
  dlg.showModal();
}

// ---------- Activity screen ----------
function when(iso) {
  const d = new Date(iso);
  return isNaN(d) ? iso : d.toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}
function renderActivity() {
  const el = $("#view-activity");
  el.innerHTML = `
    <h2>Activity</h2>
    <p class="sub">What Belvedere did. Moves and renames can be undone. Files sent to the Recycle Bin can be restored in Windows.</p>
    <div class="bar"><button class="btn" id="clear-log">Clear list</button></div>`;
  if (!state.activity.length) {
    el.insertAdjacentHTML("beforeend", `<div class="empty">Nothing yet.</div>`);
  } else {
    const rows = state.activity.map((a) => `
      <tr>
        <td>${esc(when(a.time))}</td><td>${esc(a.rule)}</td>
        <td class="${a.ok ? "ok" : "err"}">${esc(a.kind)}${a.undone ? " (undone)" : ""}</td>
        <td>${esc(a.from)}${a.to ? "<br><small>to " + esc(a.to) + "</small>" : ""}${a.message ? `<br><small class="err">${esc(a.message)}</small>` : ""}</td>
        <td>${a.ok && !a.undone && (a.kind === "moved" || a.kind === "renamed") ? `<button class="btn small undo" data-id="${esc(a.id)}">Undo</button>` : ""}</td>
      </tr>`).join("");
    el.insertAdjacentHTML("beforeend", `<table><thead><tr><th>When</th><th>Rule</th><th>Result</th><th>File</th><th></th></tr></thead><tbody>${rows}</tbody></table>`);
  }
  el.querySelectorAll(".undo").forEach((b) => b.addEventListener("click", async () => {
    try { await call("undo_activity", { id: b.dataset.id }); toast("Undone."); } catch (err) { toast(String(err)); }
    refresh();
  }));
  $("#clear-log", el).addEventListener("click", async () => { await call("clear_activity"); refresh(); });
}

// ---------- Settings screen ----------
function renderSettings() {
  const s = state.settings;
  const el = $("#view-settings");
  el.innerHTML = `
    <h2>Settings</h2>
    <p class="sub">Changes are saved when you select Save.</p>
    <div class="card" style="display:grid;gap:1rem;max-width:34rem">
      <label class="field">Check folders every (minutes)<input type="number" id="s-every" min="1" step="1" style="width:8rem"></label>
      <label class="field">Skip files changed in the last (seconds)<input type="number" id="s-settle" min="0" step="1" style="width:8rem">
        <small style="font-weight:400">Protects downloads that are still being written.</small></label>
      <label class="row"><input type="checkbox" id="s-login"> Start Belvedere when I sign in to Windows</label>
      <div><button class="btn primary" id="s-save">Save settings</button></div>
    </div>`;
  $("#s-every", el).value = s.check_every_minutes;
  $("#s-settle", el).value = s.settle_seconds;
  $("#s-login", el).checked = s.start_at_login;
  $("#s-save", el).addEventListener("click", async () => {
    try {
      await call("save_settings", { settings: {
        check_every_minutes: parseInt($("#s-every", el).value, 10) || 0,
        settle_seconds: parseInt($("#s-settle", el).value, 10) || 0,
        start_at_login: $("#s-login", el).checked,
      } });
      toast("Settings saved.");
      refresh();
    } catch (err) { toast(String(err)); }
  });
}

refresh();
setInterval(() => { if (!$("#editor").open) refresh(); }, 15000);
