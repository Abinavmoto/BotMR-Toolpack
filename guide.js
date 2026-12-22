"use strict";
const el = (id) => document.getElementById(id);
const version = el("version").textContent;
const repo = "https://github.com/Abinavmoto/BotMR-Toolpack";
const assetBase = repo + "/releases/download/" + version + "/";
const targets = {
  linux: ["Linux x86-64", "x86_64-unknown-linux-musl"],
  mac: ["macOS Apple silicon", "aarch64-apple-darwin"],
  windows: ["Windows x86-64", "x86_64-pc-windows-msvc"],
};
const configs = {
  cursor: ".cursor/mcp.json",
  codex: ".codex/config.toml",
  gemini: ".gemini/settings.json",
  claude: ".mcp.json",
};

const theme = el("theme");
function paint() {
  document.documentElement.dataset.theme = "overprint-" + theme.value;
}
try {
  const saved = localStorage.getItem("toolpack-theme");
  if (Array.from(theme.options).some((o) => o.value === saved)) theme.value = saved;
} catch {
  /* File URLs and private windows may block storage. */
}
paint();
theme.addEventListener("change", () => {
  paint();
  try {
    localStorage.setItem("toolpack-theme", theme.value);
  } catch {
    /* optional */
  }
});

const motion = el("motion");
const preference = matchMedia("(prefers-reduced-motion: reduce)");
function showMotionControl() {
  motion.hidden = preference.matches;
}
preference.addEventListener("change", showMotionControl);
showMotionControl();
motion.addEventListener("click", () => {
  const paused = motion.parentElement.classList.toggle("paused");
  motion.querySelector("use").setAttribute("href", paused ? "#play" : "#pause");
  motion.title = paused ? "Play animation" : "Pause animation";
  motion.setAttribute("aria-label", motion.title);
});

function choice(id) {
  return el(id).querySelector('[aria-pressed="true"]').dataset;
}
function group(id, render) {
  const buttons = el(id).querySelectorAll("button");
  for (const button of buttons)
    button.addEventListener("click", () => {
      for (const b of buttons) b.setAttribute("aria-pressed", String(b === button));
      render();
    });
}
const fmt = (n) => n.toLocaleString("en-US");
// Exact cumulative get_issue token counts in docs/evidence/triage.json replay order.
// Keep these inline so the guide also works when opened from an extracted ZIP.
// prettier-ignore
const cumulativeTokens = [
  0, 1713, 3070, 4644, 7270, 9311, 15701, 19440, 20931, 22432, 24968, 27522, 30087, 32170, 35018, 36669,
  40058, 41451, 42696, 43989, 44990, 46640, 47912, 49449, 50674, 51915, 53675, 55616, 57732, 59698,
  61470, 63592, 65283, 67053, 68516, 70112, 71653, 73485, 75026, 78852, 80642, 82095, 85327, 87362,
  89176, 91924, 93621, 95268, 101103, 104085, 106649
];

// Response counts from the linked reports. No GitHub or model requests.
const runs = {
  issues: { baseline: "Raw GitHub records", path: "TRIAGE.md" },
  file: { baseline: "All 12 records", path: "evidence/mcp-fixture-beta.json", raw: 4397, tool: 1203 },
  history: { baseline: "git log -n 20", path: "LOCAL.md", raw: 1616, tool: 900 },
  questions: { baseline: "Ordinary commands", path: "AGENT_BENCHMARK.md", raw: 190, tool: 327 },
};

function updateTriage() {
  const count = Number(el("bodies").value);
  const extra = cumulativeTokens[count];
  el("bodies").style.setProperty("--ratio", count * 2 + "%");
  el("bodies").setAttribute("aria-valuetext", count + " of 50 issues");
  el("requested").textContent = count;
  for (const row of el("breakdown").querySelectorAll("tbody tr")) {
    if (row.id === "raw") continue;
    row.cells[1].textContent = 5 + count;
    row.cells[2].textContent = fmt(Number(row.dataset.tokens) + extra);
  }
  return [Number(el("raw").dataset.tokens), Number(el("brief").dataset.tokens) + extra];
}

function compare() {
  const { scene } = choice("scenes");
  const run = runs[scene];
  const selected = scene === "issues" ? "triage" : scene;
  for (const scenario of document.querySelectorAll(".scenario"))
    scenario.hidden = scenario.id !== selected;
  el("breakdown").hidden = scene !== "issues";
  el("evidence").href = repo + "/blob/main/docs/" + run.path;
  let { raw, tool } = run;
  if (scene === "issues") [raw, tool] = updateTriage();
  if (scene === "file") {
    const open = choice("views").view === "detail";
    if (open) tool += 397;
    el("answer").textContent = open ? "café_தமிழ்.txt · FIX-001" : "#1 · Preserve Unicode filenames";
  }
  el("raw-label").textContent = run.baseline;
  el("raw-count").textContent = fmt(raw);
  el("tool-count").textContent = fmt(tool);
  el("raw-bar").style.width = (100 * raw) / Math.max(raw, tool) + "%";
  el("tool-bar").style.width = (100 * tool) / Math.max(raw, tool) + "%";
  el("delta").textContent =
    (Math.abs(1 - tool / raw) * 100).toFixed(1) + (tool > raw ? "% more" : "% fewer");
  el("delta").toggleAttribute("data-more", tool > raw);
  el("feedback").textContent =
    fmt(tool) + " response tokens with Toolpack, " + el("delta").textContent + " than " + run.baseline;
}
group("scenes", compare);
group("views", compare);
el("bodies").addEventListener("input", compare);
compare();

function previewSettings() {
  const { client } = choice("clients");
  el("config-file").textContent = configs[client];
  const include = el("add-repo").checked;
  const name = el("repository").value.trim();
  const valid =
    !include ||
    (!name.includes("..") &&
      !name.includes("-/") &&
      /^[a-zA-Z0-9][a-zA-Z0-9-]{0,38}\/(?!\.{1,2}$)[a-zA-Z0-9_.-]{1,100}$/.test(name));
  el("repo-field").hidden = !include;
  el("repo-error").hidden = valid;
  el("repository").setAttribute("aria-invalid", String(!valid));
  el("apply-step").hidden = !valid;
  el("preview").closest(".snippet").hidden = !valid;
  const cmd = "toolpack init --client " + client + (include ? " --github " + name : "");
  el("preview").textContent = valid ? cmd : "";
  el("apply").textContent = valid ? cmd + " --yes\ntoolpack doctor" : "";
}
el("repository").addEventListener("input", previewSettings);
el("add-repo").addEventListener("change", previewSettings);

function commands() {
  const { os } = choice("platforms");
  const { client } = choice("clients");
  const win = os === "windows";
  const source = os === "source";
  const binary = win ? "toolpack.exe" : source ? "target/release/toolpack" : "toolpack";
  const path = win ? ".\\" + binary : "./" + binary;
  const python = win ? "py -3" : "python3";
  let setup;

  el("archive").hidden = source;
  el("source").hidden = !source;
  if (source) {
    setup = [
      "git clone --branch " + version + " --depth 1 " + repo + ".git",
      "cd BotMR-Toolpack",
      "cargo build --release --locked",
    ];
  } else {
    const [label, target] = targets[os];
    const stem = "botmr-toolpack-" + version.slice(1) + "-" + target;
    const zip = stem + ".zip";
    el("download").href = assetBase + zip;
    el("download").querySelector("span").textContent = label + " ZIP";
    el("checksums").href = assetBase + "SHA256SUMS";
    el("hash").textContent = win
      ? "Get-FileHash .\\" + zip + " -Algorithm SHA256"
      : (os === "mac" ? "shasum -a 256 " : "sha256sum ") + zip;
    setup = win
      ? ["Expand-Archive .\\" + zip + " -DestinationPath .", "Set-Location .\\" + stem]
      : ["unzip " + zip, "cd " + stem, "chmod +x toolpack"];
  }
  el("setup").textContent = [...setup, path + " --version", path + " demo"].join("\n");
  el("json-demo").textContent = path + " demo --json";
  el("smoke").textContent = python + " scripts/mcp_smoke.py --binary " + path;
  el("offline").textContent = path + " measure examples/issues.raw.json --json";
  el("optimize").textContent =
    path + " optimize examples/issues.raw.json --policy examples/issues.policy.json --out first-run";
  el("verify").textContent =
    path +
    " verify examples/issues.raw.json first-run/optimized.json --policy examples/issues.policy.json --json";
  el("reject").textContent =
    path +
    " verify examples/issues.raw.json examples/issues.broken-url.json --policy examples/issues.policy.json --json";

  previewSettings();
  if (client === "gemini" || client === "cursor") {
    const dir = win ? "C:\\Tools\\Toolpack\\" : "/absolute/path/to/Toolpack/";
    const fixture = dir + (win ? "examples\\github-demo.json" : "examples/github-demo.json");
    el("register").textContent =
      "Replace both paths with absolute paths. Merge this example into " +
      configs[client] +
      " in a test project.";
    el("config").textContent = JSON.stringify(
      {
        mcpServers: {
          "toolpack-demo": {
            command: dir + binary,
            args: ["mcp", "github", "--repo", "demo/toolpack", "--fixture", fixture],
          },
        },
      },
      null,
      2,
    );
  } else {
    const codex = client === "codex";
    const prefix = codex
      ? "codex mcp add toolpack-demo -- "
      : "claude mcp add --transport stdio toolpack-demo -- ";
    const here = win ? "$PWD\\" : "$PWD/";
    const fixture = win ? "examples\\github-demo.json" : "examples/github-demo.json";
    el("register").textContent =
      "From the extracted or built directory, run this in your " +
      (win ? "PowerShell" : "shell") +
      " session to register the synthetic fixture with " +
      (codex ? "Codex." : "Claude Code.");
    el("config").textContent =
      prefix +
      '"' +
      here +
      binary +
      '" mcp github --repo demo/toolpack --fixture "' +
      here +
      fixture +
      '"';
  }
}

group("platforms", commands);
group("clients", commands);
commands();

function addCopy(snippet) {
  const button = document.createElement("button");
  const code = snippet.querySelector("code");
  let timer;
  button.type = "button";
  button.className = "op-button";
  button.dataset.tone = "quiet";
  button.title = "Copy";
  button.setAttribute("aria-label", "Copy " + (code.id || "prompt"));
  button.innerHTML = '<svg class="icon" aria-hidden="true"><use href="#copy"/></svg>';
  button.addEventListener("click", async () => {
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.querySelector("use").setAttribute("href", "#ok");
      el("feedback").textContent = "Copied to clipboard.";
    } catch {
      const range = document.createRange();
      range.selectNodeContents(code);
      const selection = window.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      el("feedback").textContent = "Copy the selected text manually.";
      button.classList.add("manual");
      button.title = "Copy the selected text manually";
    }
    timer = setTimeout(() => {
      button.querySelector("use").setAttribute("href", "#copy");
      button.title = "Copy";
      button.classList.remove("manual");
    }, 2000);
  });
  snippet.append(button);
}
document.querySelectorAll(".snippet").forEach(addCopy);

function openLinkedExample() {
  const node = document.getElementById(location.hash.slice(1));
  if (node?.id === "triage") el("scenes").querySelector("[data-scene=issues]").click();
  if (node?.matches("details.extra")) {
    node.open = true;
    node.scrollIntoView();
  }
}
window.addEventListener("hashchange", openLinkedExample);
openLinkedExample();
