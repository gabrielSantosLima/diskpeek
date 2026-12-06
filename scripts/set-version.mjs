#!/usr/bin/env node
// Syncs the crate version with the release tag before the build.
// Usage: TAG=v1.2.3 node scripts/set-version.mjs
import { readFileSync, writeFileSync } from "node:fs";

const tag = process.env.TAG ?? "";
if (!tag) {
  console.log("No tag; keeping the Cargo.toml version.");
  process.exit(0);
}

const version = tag.replace(/^v/, "");
const path = "Cargo.toml";
const source = readFileSync(path, "utf8");
const next = source.replace(/^version = ".*"$/m, `version = "${version}"`);

if (next === source) {
  console.log(`Cargo.toml already at ${version}.`);
} else {
  writeFileSync(path, next);
  console.log(`Cargo.toml version = ${version}`);
}
