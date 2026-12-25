#!/usr/bin/env node
// Stamps one release version into every version file of the project.
// Usage: node scripts/release/set-version.mjs <X.Y.Z> [--root <dir>]
// Prints the Android versionCode (X*1000000 + Y*1000 + Z) on the last line as `versionCode=<n>`.
// If GITHUB_ENV is set, also exports SEMESTER_RELEASE_VERSION and SEMESTER_RELEASE_VERSION_CODE.
import { existsSync, readFileSync, writeFileSync, appendFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const rootFlag = args.indexOf('--root');
const root = resolve(rootFlag >= 0 ? args[rootFlag + 1] : fileURLToPath(new URL('../..', import.meta.url)));
const version = args.find((a, i) => !a.startsWith('--') && (rootFlag < 0 || i !== rootFlag + 1));

const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(version ?? '');
if (!match) {
    console.error('Usage: node scripts/release/set-version.mjs <X.Y.Z> [--root <dir>]');
    process.exit(1);
}
const [major, minor, patch] = match.slice(1).map(Number);
if (minor > 999 || patch > 999 || major > 2000) {
    console.error('Version components are out of range for the Android versionCode scheme.');
    process.exit(1);
}
const versionCode = major * 1_000_000 + minor * 1_000 + patch;

const touched = [];
function edit(relativePath, transform, { optional = false } = {}) {
    const path = join(root, relativePath);
    if (!existsSync(path)) {
        if (optional) return;
        throw new Error(`Missing version file: ${relativePath}`);
    }
    const before = readFileSync(path, 'utf8');
    const after = transform(before);
    if (after === before) {
        touched.push(`${relativePath} (unchanged)`);
        return;
    }
    writeFileSync(path, after, 'utf8');
    touched.push(relativePath);
}

function requireReplace(text, pattern, replacement, label) {
    if (!pattern.test(text)) throw new Error(`Could not find ${label}`);
    return text.replace(pattern, replacement);
}

// package.json files: replace only the first top-level "version" value (keeps formatting).
for (const file of ['package.json', 'frontend/package.json']) {
    edit(file, (t) => requireReplace(t, /("version"\s*:\s*)"[^"]*"/, `$1"${version}"`, `version in ${file}`));
}

// package-lock.json: root "version" and packages[""].version.
edit('package-lock.json', (t) => {
    const lock = JSON.parse(t);
    lock.version = version;
    if (lock.packages?.['']) lock.packages[''].version = version;
    return `${JSON.stringify(lock, null, 2)}\n`;
}, { optional: true });

// Tauri config.
edit('src-tauri/tauri.conf.json', (t) => requireReplace(t, /("version"\s*:\s*)"[^"]*"/, `$1"${version}"`, 'version in tauri.conf.json'));

// Cargo manifests ([package] version) and lock entries for workspace crates.
const crates = [
    ['src-tauri/Cargo.toml', 'semester'],
    ['semester-core/Cargo.toml', 'semester-core'],
];
for (const [file] of crates) {
    edit(file, (t) => requireReplace(t, /(\[package\][^\[]*?\nversion\s*=\s*)"[^"]*"/, `$1"${version}"`, `[package] version in ${file}`));
}
for (const lockFile of ['src-tauri/Cargo.lock', 'semester-core/Cargo.lock', 'Cargo.lock']) {
    edit(lockFile, (t) => {
        let out = t;
        for (const [, name] of crates) {
            out = out.replace(new RegExp(`(\\[\\[package\\]\\]\\r?\\nname = "${name}"\\r?\\nversion = )"[^"]*"`), `$1"${version}"`);
        }
        return out;
    }, { optional: true });
}

// Android Gradle defaults (CI also passes -PappVersion / -PversionCode explicitly).
edit('semester-android/app/build.gradle.kts', (t) => {
    let out = requireReplace(t, /(gradleProperty\("appVersion"\)\.orElse\()"[^"]*"/, `$1"${version}"`, 'appVersion default');
    out = requireReplace(out, /(gradleProperty\("versionCode"\)\.orElse\()"[^"]*"/, `$1"${versionCode}"`, 'versionCode default');
    return out;
});

console.log(`Stamped version ${version}:`);
for (const file of touched) console.log(`  - ${file}`);

if (process.env.GITHUB_ENV) {
    appendFileSync(process.env.GITHUB_ENV, `SEMESTER_RELEASE_VERSION=${version}\nSEMESTER_RELEASE_VERSION_CODE=${versionCode}\n`);
}
console.log(`versionCode=${versionCode}`);
