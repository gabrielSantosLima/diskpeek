#!/usr/bin/env node
// Builds the benchmark figures and the README summary from the JSON files
// written by run-windows.ps1 and run-linux.sh.
//
// Usage: node scripts/bench/chart.mjs
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..", "..");
const outAssets = join(repo, "assets");
const outDocs = join(repo, "docs", "benchmarks");

const commands = ["scan", "big", "dirs"];
const platformLabels = { windows: "Windows", linux: "Linux (WSL2)" };
const baselineNames = { windows: "PowerShell", linux: "find/du" };

function load(path) {
  return JSON.parse(readFileSync(path, "utf8").replace(/^\uFEFF/, ""));
}

function loadOptional(path) {
  try {
    return load(path);
  } catch {
    return null;
  }
}

function stats(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  const median =
    sorted.length % 2 === 1
      ? sorted[(sorted.length - 1) / 2]
      : (sorted[sorted.length / 2 - 1] + sorted[sorted.length / 2]) / 2;
  const rank = Math.ceil(0.95 * sorted.length);
  const p95 = sorted[Math.min(sorted.length - 1, Math.max(0, rank - 1))];
  return { median, p95, min: sorted[0], max: sorted[sorted.length - 1], n: sorted.length };
}

function formatMs(ms) {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 10000) return `${(ms / 1000).toFixed(2)} s`;
  if (ms < 60000) return `${(ms / 1000).toFixed(1).replace(/\.0$/, "")} s`;
  const minutes = Math.floor(ms / 60000);
  const seconds = Math.round((ms % 60000) / 1000);
  return seconds === 0 ? `${minutes}m` : `${minutes}m ${seconds}s`;
}

function formatTick(ms) {
  const seconds = ms / 1000;
  return seconds >= 1 ? `${Math.round(seconds)}s` : `${seconds.toFixed(1)}s`;
}

function formatRatio(value) {
  if (value >= 10) return `${value.toFixed(0)}×`;
  if (value >= 1) return `${value.toFixed(1)}×`;
  return `${value.toFixed(2)}×`;
}

function formatBytes(bytes) {
  const gib = 1024 ** 3;
  const mib = 1024 ** 2;
  if (bytes >= 1024 * gib) return `${(bytes / (1024 * gib)).toFixed(1)} TB`;
  if (bytes >= gib) return `${(bytes / gib).toFixed(1)} GB`;
  if (bytes >= mib) return `${(bytes / mib).toFixed(1)} MB`;
  return `${bytes} B`;
}

const escape = (value) =>
  String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

const windows = loadOptional(join(outDocs, "results-windows.json"));
const linux = loadOptional(join(outDocs, "results-linux.json"));
if (!windows) throw new Error("results-windows.json is required");

const sources = { windows, ...(linux ? { linux } : {}) };
const platforms = Object.keys(sources);

function tickCandidates() {
  const candidates = [];
  for (let exp = -1; exp <= 6; exp++) {
    for (const mult of [1, 2, 5]) candidates.push(mult * 10 ** exp * 1000);
  }
  return candidates;
}

function niceTicks(min, max) {
  const candidates = tickCandidates();
  const low = [...candidates].reverse().find((tick) => tick <= min * 0.95) ?? candidates[0];
  let high = candidates.find((tick) => tick >= max * 1.05) ?? candidates.at(-1);
  if (high > max * 1.3) high = max * 1.25;
  const ticks = candidates.filter((tick) => tick >= low && tick <= high);
  return { low, high: high > low ? high : low * 10, ticks };
}

const theme = (dark) =>
  dark
    ? {
        bg: "#0d1117",
        text: "#eef1f7",
        muted: "#9aa2b4",
        grid: "#333b4d",
        connector: "#3a4356",
        accent: "#7c9cff",
        baseline: "#7d8798",
      }
    : {
        bg: "#ffffff",
        text: "#11131a",
        muted: "#4f5767",
        grid: "#dfe3ec",
        connector: "#9aa2b4",
        accent: "#2a4bd7",
        baseline: "#7c8496",
      };

const font = "system-ui, -apple-system, 'Segoe UI', sans-serif";
const width = 760;
const labelX = 24;
const plotLeft = 196;
const plotRight = 536;
const valueX = 566;
const speedX = 736;
const top = 100;
const rowHeight = 46;
const footer = 62;

const rows = [];
for (const command of commands) {
  for (const platform of platforms) {
    const entry = sources[platform].commands[command];
    const diskpeek = stats(entry.tools.diskpeek.samplesMs);
    const baselineTools = Object.keys(entry.tools)
      .filter((tool) => entry.tools[tool].kind === "baseline")
      .sort((a, b) => (a === "baseline_parallel" ? 1 : 0) - (b === "baseline_parallel" ? 1 : 0));
    for (const tool of baselineTools) {
      rows.push({
        command,
        platform,
        tool,
        variant: tool === "baseline_parallel" ? "parallel" : "serial",
        diskpeek,
        baseline: stats(entry.tools[tool].samplesMs),
      });
    }
  }
}

const perCommand = {};
for (const command of commands) {
  perCommand[command] = rows.filter((row) => row.command === command);
}

const externalRows = [];
for (const command of commands) {
  for (const platform of platforms) {
    const entry = sources[platform].commands[command];
    for (const [tool, data] of Object.entries(entry.tools)) {
      if (data.kind !== "external") continue;
      externalRows.push({
        command,
        platform,
        tool,
        diskpeek: stats(entry.tools.diskpeek.samplesMs),
        external: stats(data.samplesMs),
      });
    }
  }
}

const allValues = rows.flatMap((row) => [row.diskpeek.median, row.baseline.median]);
const { low, high, ticks } = niceTicks(Math.min(...allValues), Math.max(...allValues));

function scale(value) {
  const lo = Math.log10(low);
  const hi = Math.log10(high);
  return plotLeft + ((Math.log10(value) - lo) / (hi - lo)) * (plotRight - plotLeft);
}

function describe(command, entry) {
  const match = entry.arguments.match(/--min[ =](\d+)\s?M/i);
  const min = match ? Number(match[1]) : null;
  if (command === "scan") return "scan — walk the whole tree";
  if (command === "big") return min ? `big — files at or above ${min} MB` : "big — largest files";
  return min ? `dirs — cache folders at or above ${min} MB` : "dirs — cache folders";
}

function runLabel() {
  const counts = platforms.map((platform) => sources[platform].protocol.runs);
  const unique = [...new Set(counts)];
  if (unique.length === 1) {
    return unique[0] === 1 ? "single run" : `median of ${unique[0]} runs`;
  }
  return platforms
    .map((platform) => `${sources[platform].protocol.runs} ${platformLabels[platform]}`)
    .join(" / ");
}

function render(command, dark) {
  const colors = theme(dark);
  const commandRows = perCommand[command];
  const platformOrder = [...new Set(commandRows.map((row) => row.platform))];
  const groupGap = 48;
  const height = top + commandRows.length * rowHeight +
    Math.max(0, platformOrder.length - 1) * groupGap + footer;

  const first = commandRows[0];
  const dataset = sources[first.platform].dataset;
  const meta = sources.windows;

  const parts = [];
  parts.push(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="${escape(
      describe(command, sources[first.platform].commands[command]),
    )} on ${escape(platforms.map((platform) => platformLabels[platform]).join(" and "))}: diskpeek versus the native baseline, log scale, lower is better">`,
  );
  parts.push(`<rect width="${width}" height="${height}" fill="${colors.bg}"/>`);
  parts.push(
    `<text x="${labelX}" y="34" font-family="${font}" font-size="19" font-weight="700" fill="${colors.text}">${escape(describe(command, sources[first.platform].commands[command]))}</text>`,
  );
  parts.push(
    `<text x="${labelX}" y="56" font-family="${font}" font-size="12.5" fill="${colors.muted}">same tree on both platforms · lower is better · log scale</text>`,
  );

  // Legend.
  const legendY = 80;
  parts.push(`<circle cx="${labelX + 5}" cy="${legendY - 4}" r="6" fill="${colors.accent}"/>`);
  parts.push(
    `<text x="${labelX + 18}" y="${legendY}" font-family="${font}" font-size="13" fill="${colors.text}">diskpeek</text>`,
  );
  parts.push(
    `<circle cx="${labelX + 110}" cy="${legendY - 4}" r="6" fill="${colors.bg}" stroke="${colors.baseline}" stroke-width="2.5"/>`,
  );
  parts.push(
    `<text x="${labelX + 124}" y="${legendY}" font-family="${font}" font-size="13" fill="${colors.text}">native baseline</text>`,
  );
  parts.push(
    `<text x="${valueX}" y="${legendY}" font-family="${font}" font-size="11" fill="${colors.muted}">diskpeek → baseline</text>`,
    `<text x="${speedX}" y="${legendY}" font-family="${font}" font-size="11" fill="${colors.muted}" text-anchor="end">× slower</text>`,
  );

  // Vertical grid and tick labels.
  const gridTop = top - 2;
  const gridBottom = top + commandRows.length * rowHeight + Math.max(0, platformOrder.length - 1) * groupGap - 14;
  let lastLabelX = -Infinity;
  for (const tick of ticks) {
    const x = scale(tick);
    if (x - lastLabelX >= 54) {
      parts.push(
        `<line x1="${x.toFixed(1)}" y1="${gridTop}" x2="${x.toFixed(1)}" y2="${gridBottom}" stroke="${colors.grid}" stroke-width="1"/>`,
      );
      parts.push(
        `<text x="${x.toFixed(1)}" y="${height - 62}" font-family="${font}" font-size="12" fill="${colors.muted}" text-anchor="middle" font-variant-numeric="tabular-nums">${escape(formatTick(tick))}</text>`,
      );
      lastLabelX = x;
    }
  }

  let cursorY = top;
  let previousPlatform = null;
  commandRows.forEach((row) => {
    if (previousPlatform && row.platform !== previousPlatform) cursorY += groupGap;
    const y = cursorY;
    cursorY += rowHeight;
    previousPlatform = row.platform;
    const center = y + 12;
    const dpX = scale(row.diskpeek.median);
    const baseX = scale(row.baseline.median);
    const speedup = row.baseline.median / row.diskpeek.median;

    parts.push(
      `<text x="${labelX}" y="${center + 5}" font-family="${font}" font-size="12.5" font-weight="600" fill="${colors.text}">${escape(`${platformLabels[row.platform]} · ${row.variant}`)}</text>`,
    );
    const dotGap = Math.abs(dpX - baseX);
    const close = dotGap < 16;
    const midX = (dpX + baseX) / 2;
    const nearParity = speedup >= 0.9 && speedup <= 1.1;

    if (close) {
      parts.push(
        `<circle cx="${midX.toFixed(1)}" cy="${center}" r="7.5" fill="${colors.bg}" stroke="${colors.baseline}" stroke-width="2.5"/>`,
      );
      parts.push(
        `<circle cx="${midX.toFixed(1)}" cy="${center}" r="3.5" fill="${colors.accent}"/>`,
      );
    } else {
      parts.push(
        `<line x1="${Math.min(dpX, baseX).toFixed(1)}" y1="${center}" x2="${Math.max(dpX, baseX).toFixed(1)}" y2="${center}" stroke="${colors.connector}" stroke-width="3" stroke-linecap="round"/>`,
      );
      parts.push(
        `<circle cx="${dpX.toFixed(1)}" cy="${center}" r="7.5" fill="${colors.accent}"/>`,
      );
      parts.push(
        `<circle cx="${baseX.toFixed(1)}" cy="${center}" r="6.5" fill="${colors.bg}" stroke="${colors.baseline}" stroke-width="2.5"/>`,
      );
    }

    parts.push(
      `<text x="${valueX}" y="${center + 5}" font-family="${font}" font-size="12.5" fill="${colors.text}" font-variant-numeric="tabular-nums">${escape(
        `${formatMs(row.diskpeek.median)} → ${formatMs(row.baseline.median)}`,
      )}</text>`,
    );
    parts.push(
      `<text x="${speedX}" y="${center + 5}" font-family="${font}" font-size="13.5" font-weight="700" fill="${colors.text}" text-anchor="end" font-variant-numeric="tabular-nums">${nearParity ? "≈ " : ""}${formatRatio(speedup)}</text>`,
    );
  });

  const runs = runLabel();
  parts.push(
    `<text x="${labelX}" y="${height - 36}" font-family="${font}" font-size="12.5" fill="${colors.muted}" font-variant-numeric="tabular-nums">${escape(
      `${formatBytes(dataset.bytes)} · ${dataset.files.toLocaleString("en-US")} files · ${dataset.folders.toLocaleString("en-US")} folders`,
    )}</text>`,
  );
  parts.push(
    `<text x="${labelX}" y="${height - 16}" font-family="${font}" font-size="12.5" fill="${colors.muted}">${escape(
      `${meta.host.cpu} · ${meta.host.cores} threads · ${runs}`,
    )}</text>`,
  );
  parts.push("</svg>");

  return `${parts.join("\n")}\n`;
}

for (const command of commands) {
  for (const dark of [false, true]) {
    const suffix = dark ? "-dark" : "";
    const path = join(outAssets, `benchmark-${command}${suffix}.svg`);
    writeFileSync(path, render(command, dark));
    console.log(`wrote ${path}`);
  }
}

const toolLabels = { wiztree: "WizTree", wiztree_admin: "WizTree (MFT)", ncdu: "ncdu" };

function renderTools(dark) {
  const colors = theme(dark);
  const toolRows = externalRows.filter((row) => row.command === "scan");
  if (!toolRows.length) return null;

  const values = toolRows.flatMap((row) => [row.diskpeek.median, row.external.median]);
  const domain = niceTicks(Math.min(...values), Math.max(...values));
  const localScale = (value) =>
    plotLeft +
    ((Math.log10(value) - Math.log10(domain.low)) /
      (Math.log10(domain.high) - Math.log10(domain.low))) *
      (plotRight - plotLeft);

  const gridBottom = top + toolRows.length * rowHeight - 14;
  const tickY = gridBottom + 18;
  const noteY = tickY + 22;
  const datasetY = noteY + 20;
  const hostY = datasetY + 18;
  const height = hostY + 12;
  const parts = [];
  parts.push(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-label="scan time: diskpeek versus popular third-party analyzers, log scale, lower is better">`,
  );
  parts.push(`<rect width="${width}" height="${height}" fill="${colors.bg}"/>`);
  parts.push(
    `<text x="${labelX}" y="34" font-family="${font}" font-size="19" font-weight="700" fill="${colors.text}">scan — diskpeek vs popular tools</text>`,
  );
  parts.push(
    `<text x="${labelX}" y="56" font-family="${font}" font-size="12.5" fill="${colors.muted}">same tree · median of ${sources.windows.protocol.runs} runs · log scale</text>`,
  );

  parts.push(`<circle cx="${labelX + 5}" cy="76" r="6" fill="${colors.accent}"/>`);
  parts.push(
    `<text x="${labelX + 18}" y="80" font-family="${font}" font-size="13" fill="${colors.text}">diskpeek</text>`,
  );
  parts.push(
    `<circle cx="${labelX + 110}" cy="76" r="6" fill="${colors.bg}" stroke="${colors.baseline}" stroke-width="2.5"/>`,
  );
  parts.push(
    `<text x="${labelX + 124}" y="80" font-family="${font}" font-size="13" fill="${colors.text}">analyzer</text>`,
  );
  parts.push(
    `<text x="650" y="80" font-family="${font}" font-size="11" fill="${colors.muted}" text-anchor="end">diskpeek → tool</text>`,
  );
  parts.push(
    `<text x="${speedX}" y="80" font-family="${font}" font-size="11" fill="${colors.muted}" text-anchor="end">× slower</text>`,
  );

  let lastLabelX = -Infinity;
  for (const tick of domain.ticks) {
    const x = localScale(tick);
    if (x - lastLabelX >= 54) {
      parts.push(
        `<line x1="${x.toFixed(1)}" y1="${top - 2}" x2="${x.toFixed(1)}" y2="${gridBottom}" stroke="${colors.grid}" stroke-width="1"/>`,
      );
      parts.push(
        `<text x="${x.toFixed(1)}" y="${tickY}" font-family="${font}" font-size="12" fill="${colors.muted}" text-anchor="middle" font-variant-numeric="tabular-nums">${escape(formatTick(tick))}</text>`,
      );
      lastLabelX = x;
    }
  }

  toolRows.forEach((row, index) => {
    const y = top + index * rowHeight;
    const center = y + 12;
    const dpX = localScale(row.diskpeek.median);
    const toolX = localScale(row.external.median);
    const ratio = row.external.median / row.diskpeek.median;
    const toolLabel = toolLabels[row.tool] ?? row.tool;
    const caveat = row.tool === "wiztree" ? " †" : row.tool === "ncdu" ? " ‡" : "";
    const label = `${platformLabels[row.platform]} · ${toolLabel}${caveat}`;

    parts.push(
      `<text x="${labelX}" y="${center + 5}" font-family="${font}" font-size="12.5" font-weight="600" fill="${colors.text}">${escape(label)}</text>`,
    );
    const dpMinX = localScale(row.diskpeek.min);
    const dpMaxX = localScale(row.diskpeek.max);
    const toolMinX = localScale(row.external.min);
    const toolMaxX = localScale(row.external.max);
    for (const [lo, hi] of [
      [dpMinX, dpMaxX],
      [toolMinX, toolMaxX],
    ]) {
      if (Math.abs(hi - lo) < 6) continue;
      parts.push(
        `<line x1="${lo.toFixed(1)}" y1="${center + 4}" x2="${hi.toFixed(1)}" y2="${center + 4}" stroke="${colors.baseline}" stroke-width="1"/>`,
        `<line x1="${lo.toFixed(1)}" y1="${center + 1}" x2="${lo.toFixed(1)}" y2="${center + 7}" stroke="${colors.baseline}" stroke-width="1"/>`,
        `<line x1="${hi.toFixed(1)}" y1="${center + 1}" x2="${hi.toFixed(1)}" y2="${center + 7}" stroke="${colors.baseline}" stroke-width="1"/>`,
      );
    }
    parts.push(
      `<line x1="${Math.min(dpX, toolX).toFixed(1)}" y1="${center}" x2="${Math.max(dpX, toolX).toFixed(1)}" y2="${center}" stroke="${colors.connector}" stroke-width="3" stroke-linecap="round"/>`,
    );
    parts.push(`<circle cx="${dpX.toFixed(1)}" cy="${center}" r="7.5" fill="${colors.accent}"/>`);
    parts.push(
      `<circle cx="${toolX.toFixed(1)}" cy="${center}" r="6.5" fill="${colors.bg}" stroke="${colors.baseline}" stroke-width="2.5"/>`,
    );
    const toolSpread = row.external.max / row.external.min;
    const span = (a, b) =>
      a >= 1000 && b >= 1000
        ? `${(a / 1000).toFixed(1)}–${(b / 1000).toFixed(1)} s`
        : `${Math.round(a)}–${Math.round(b)} ms`;
    const precise = (ms) =>
      ms >= 10000 ? formatMs(ms) : ms >= 1000 ? `${(ms / 1000).toFixed(3)} s` : `${Math.round(ms)} ms`;
    const toolText = toolSpread > 1.2
      ? span(row.external.min, row.external.max)
      : precise(row.external.median);
    parts.push(
      `<text x="650" y="${center + 5}" font-family="${font}" font-size="13" fill="${colors.text}" text-anchor="end" font-variant-numeric="tabular-nums">${escape(
        `${formatMs(row.diskpeek.median)} → ${toolText}`,
      )}</text>`,
    );
    const spread = row.external.max / row.external.min;
    const ratioLabel = spread > 1.2
      ? `${formatRatio(row.external.min / row.diskpeek.median).replace("×", "")}–${formatRatio(
          row.external.max / row.diskpeek.median,
        )}`
      : formatRatio(ratio);
    parts.push(
      `<text x="${speedX}" y="${center + 5}" font-family="${font}" font-size="13.5" font-weight="700" fill="${colors.text}" text-anchor="end" font-variant-numeric="tabular-nums">${ratioLabel.replace("×", "")}</text>`,
    );
  });

  const dataset = sources.windows.dataset;
  parts.push(
    `<text x="${labelX}" y="${noteY}" font-family="${font}" font-size="12.5" fill="${colors.muted}">† standard walk · (MFT) = admin, NTFS MFT — CSV export dominates at this size · ‡ single thread</text>`,
  );
  parts.push(
    `<text x="${labelX}" y="${datasetY}" font-family="${font}" font-size="12.5" fill="${colors.muted}" font-variant-numeric="tabular-nums">${escape(
      `${formatBytes(dataset.bytes)} · ${dataset.files.toLocaleString("en-US")} files · ${dataset.folders.toLocaleString("en-US")} folders`,
    )}</text>`,
  );
  parts.push(
    `<text x="${labelX}" y="${hostY}" font-family="${font}" font-size="12.5" fill="${colors.muted}">${escape(
      `${sources.windows.host.cpu} · ${sources.windows.host.cores} threads`,
    )}</text>`,
  );
  parts.push("</svg>");
  return `${parts.join("\n")}\n`;
}

for (const dark of [false, true]) {
  const svg = renderTools(dark);
  if (!svg) break;
  const path = join(outAssets, `benchmark-tools${dark ? "-dark" : ""}.svg`);
  writeFileSync(path, svg);
  console.log(`wrote ${path}`);
}

if (externalRows.length) {
  const toolRows = externalRows.filter((row) => row.command === "scan");
  const lines = [
    "| Platform | Tool | diskpeek | tool | Ratio |",
    "| --- | --- | --- | --- | --- |",
    ...toolRows.map((row) => {
      const ratio = row.external.median / row.diskpeek.median;
      return `| ${platformLabels[row.platform]} | ${toolLabels[row.tool] ?? row.tool} | ${formatMs(
        row.diskpeek.median,
      )} (p95 ${formatMs(row.diskpeek.p95)}) | ${formatMs(row.external.median)} (p95 ${formatMs(
        row.external.p95,
      )}) | ${formatRatio(ratio)} |`;
    }),
    "",
  ];
  writeFileSync(join(outDocs, "summary-tools.md"), lines.join("\n"));
  console.log(`wrote ${join(outDocs, "summary-tools.md")}`);
}

function ratioText(row) {
  if (!row) return "—";
  const ratio = row.baseline.median / row.diskpeek.median;
  const approx = ratio >= 0.9 && ratio <= 1.1 ? "≈ " : "";
  return `${approx}${formatRatio(ratio)}`;
}

function timeCell(value) {
  return value ? `${formatMs(value.median)} (p95 ${formatMs(value.p95)})` : "—";
}

const lines = [
  "<table>",
  "<thead>",
  "<tr><th>Platform</th><th>Tool</th><th>Serial</th><th>Parallel</th><th>Ratio (serial / parallel)</th></tr>",
  "</thead>",
  "<tbody>",
];

for (const command of commands) {
  lines.push(`<tr><td colspan="5"><strong>${command}</strong></td></tr>`);
  for (const platform of platforms) {
    const serial = rows.find(
      (row) => row.command === command && row.platform === platform && row.variant === "serial",
    );
    const parallel = rows.find(
      (row) => row.command === command && row.platform === platform && row.variant === "parallel",
    );
    const diskpeek = serial?.diskpeek ?? parallel?.diskpeek;
    const bold = (text, flag) => (flag ? `<strong>${text}</strong>` : text);
    const dpWinsSerial = serial ? diskpeek.median <= serial.baseline.median : false;
    const dpWinsParallel = parallel ? diskpeek.median <= parallel.baseline.median : false;
    lines.push(
      `<tr><td>${platformLabels[platform]}</td><td>diskpeek</td><td>${bold(
        timeCell(diskpeek),
        dpWinsSerial,
      )}</td><td>${bold(timeCell(diskpeek), dpWinsParallel)}</td><td>—</td></tr>`,
    );
    lines.push(
      `<tr><td></td><td>${baselineNames[platform]}</td><td>${bold(
        timeCell(serial?.baseline),
        !dpWinsSerial && Boolean(serial),
      )}</td><td>${bold(
        timeCell(parallel?.baseline),
        !dpWinsParallel && Boolean(parallel),
      )}</td><td>${ratioText(serial)} / ${ratioText(parallel)}</td></tr>`,
    );
  }
}

lines.push("</tbody>", "</table>", "");
const summary = `${lines.join("\n")}\n`;

writeFileSync(join(outDocs, "summary.md"), summary);
console.log(`wrote ${join(outDocs, "summary.md")}`);
