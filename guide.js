"use strict";

const el = id => document.getElementById(id);
const version = document.querySelector(".eyebrow a").textContent;
const repo = "https://github.com/Abinavmoto/BotMR-Toolpack";
const assetBase = repo + "/releases/download/" + version + "/";
const targets = {
  linux: ["Linux x86-64", "x86_64-unknown-linux-musl"],
  mac: ["macOS Apple silicon", "aarch64-apple-darwin"],
  windows: ["Windows x86-64", "x86_64-pc-windows-msvc"]
};

// Recorded o200k_base measurements from docs/evidence/mcp-fixture-measurements.json.
const views = {
  raw: [4397, "Minified GitHub-style array",
    "The raw array includes all 12 records with their bodies, author profiles and reactions."],
  list: [1541, "list_issues",
    "All 12 rows stay in order, including one pull request. The list keeps titles and links and omits bodies."],
  detail: [1938, "list_issues + get_issue(1)",
    "Reading issue #1 adds 397 tokens and reveals the resolution code FIX-001. The other 11 bodies stay out."]
};

function showView(view) {
  const [count, operation, description] = views[view];
  const fraction = count / views.raw[0];
  el("count").textContent = count.toLocaleString("en-US");
  el("fill").style.width = fraction * 100 + "%";
  el("delta").textContent = fraction === 1 ? "Baseline" : ((1 - fraction) * 100).toFixed(2) + "% fewer";
  el("operation").textContent = operation;
  el("description").textContent = description;
}

function switchGroup(id, key, update) {
  const buttons = el(id).querySelectorAll("button");
  for (const button of buttons) {
    button.addEventListener("click", () => {
      for (const option of buttons) option.setAttribute("aria-pressed", String(option === button));
      update(button.dataset[key]);
    });
  }
}

function commands() {
  const os = el("platforms").querySelector('[aria-pressed="true"]').dataset.os;
  const client = el("clients").querySelector('[aria-pressed="true"]').dataset.client;
  const win = os === "windows";
  const source = os === "source";
  const binary = win ? "toolpack.exe" : source ? "target/release/toolpack" : "toolpack";
  const path = win ? ".\\" + binary : "./" + binary;
  const python = win ? "py -3" : "python3";
  let setup;

  el("archive").hidden = source;
  el("source").hidden = !source;
  if (source) {
    setup = ["git clone --branch " + version + " --depth 1 " + repo + ".git", "cd BotMR-Toolpack",
             "cargo build --release --locked"];
  } else {
    const [label, target] = targets[os];
    const stem = "botmr-toolpack-" + version.slice(1) + "-" + target;
    const zip = stem + ".zip";
    el("download").href = assetBase + zip;
    el("download").textContent = label + " ZIP";
    el("checksums").href = assetBase + "SHA256SUMS";
    el("hash").textContent = win ? "Get-FileHash .\\" + zip + " -Algorithm SHA256"
      : (os === "mac" ? "shasum -a 256 " : "sha256sum ") + zip;
    setup = win ? ["Expand-Archive .\\" + zip + " -DestinationPath .", "Set-Location .\\" + stem]
      : ["unzip " + zip, "cd " + stem, "chmod +x toolpack"];
  }
  el("setup").textContent = [...setup, path + " --version", path + " demo"].join("\n");
  el("smoke").textContent = python + " scripts/mcp_smoke.py --binary " + path;
  el("json-demo").textContent = path + " demo --json";
  el("measure").textContent = python + " scripts/measure_mcp_fixture.py --binary " + path + " --output new-measurements.json";
  el("offline").textContent = ["measure examples/issues.raw.json --json",
    "optimize examples/issues.raw.json --policy examples/issues.policy.json --out first-run",
    "verify examples/issues.raw.json first-run/optimized.json --policy examples/issues.policy.json --json"
  ].map(args => path + " " + args).join("\n");

  if (client === "gemini") {
    const dir = win ? "C:\\Tools\\Toolpack\\" : "/absolute/path/to/Toolpack/";
    const fixture = dir + (win ? "examples\\github-demo.json" : "examples/github-demo.json");
    el("register").textContent = "Replace both example paths with absolute paths on your machine. Merge the toolpack entry into your Gemini CLI settings.";
    el("config").textContent = JSON.stringify({mcpServers: {toolpack: {
      command: dir + binary, args: ["mcp", "github", "--repo", "demo/toolpack", "--fixture", fixture]
    }}}, null, 2);
  } else {
    const codex = client === "codex";
    const prefix = codex ? "codex mcp add toolpack -- " : "claude mcp add --transport stdio toolpack -- ";
    const here = win ? "$PWD\\" : "$PWD/";
    const fixture = win ? "examples\\github-demo.json" : "examples/github-demo.json";
    el("register").textContent = "Run this in the same " + (win ? "PowerShell" : "shell") +
      " session to register the synthetic fixture with " + (codex ? "Codex." : "Claude Code.");
    el("config").textContent = prefix + '"' + here + binary + '" mcp github --repo demo/toolpack --fixture "' + here + fixture + '"';
  }
}

function addCopy(snippet) {
  const button = document.createElement("button");
  const code = snippet.querySelector("code");
  let timer;
  button.type = "button";
  button.textContent = "Copy";
  button.setAttribute("aria-label", "Copy " + (snippet.classList.contains("prompt") ? "prompt" : "code"));
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
      el("feedback").textContent = "Copied to clipboard.";
    } catch {
      const range = document.createRange();
      range.selectNodeContents(code);
      const selection = window.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      button.textContent = "Select";
      el("feedback").textContent = "Automatic copy unavailable. Copy the selected text manually.";
    }
    clearTimeout(timer);
    timer = setTimeout(() => { button.textContent = "Copy"; el("feedback").textContent = ""; }, 2200);
  });
  snippet.append(button);
}

switchGroup("views", "view", showView);
switchGroup("platforms", "os", commands);
switchGroup("clients", "client", commands);
commands();
document.querySelectorAll(".snippet").forEach(addCopy);
