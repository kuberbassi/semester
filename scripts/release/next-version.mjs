#!/usr/bin/env node
// Prints the next release version: highest existing `vX.Y.Z` git tag, bumped.
// Usage: node scripts/release/next-version.mjs [patch|minor|major]   (default: patch)
import { execFileSync } from 'node:child_process';

const bump = (process.argv[2] || 'patch').toLowerCase();
if (!['patch', 'minor', 'major'].includes(bump)) {
    console.error(`Unknown bump "${bump}". Use patch, minor or major.`);
    process.exit(1);
}

const tags = execFileSync('git', ['tag', '--list', 'v*'], { encoding: 'utf8' })
    .split(/\r?\n/)
    .map((tag) => /^v(\d+)\.(\d+)\.(\d+)$/.exec(tag.trim()))
    .filter(Boolean)
    .map((m) => [Number(m[1]), Number(m[2]), Number(m[3])]);

tags.sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]);
let [major, minor, patch] = tags.at(-1) ?? [0, 0, 0];

if (tags.length === 0) {
    [major, minor, patch] = [1, 0, 0];
} else if (bump === 'major') {
    major += 1; minor = 0; patch = 0;
} else if (bump === 'minor') {
    minor += 1; patch = 0;
} else {
    patch += 1;
}

console.log(`${major}.${minor}.${patch}`);
