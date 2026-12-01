import { readFile, writeFile } from 'node:fs/promises';

const rawVersion = process.env.GITHUB_REF_TYPE === 'tag'
    ? process.env.GITHUB_REF_NAME
    : process.env.INPUT_RELEASE_VERSION;
const version = String(rawVersion ?? '').trim().replace(/^(?:semester-)?v/, '');
if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/.test(version)) {
    throw new Error('Use a release tag such as v1.2.3 or semester-v1.2.3, or provide a valid release_version input.');
}

const runNumber = Number.parseInt(process.env.GITHUB_RUN_NUMBER ?? '', 10);
if (!Number.isSafeInteger(runNumber) || runNumber < 1) {
    throw new Error('GITHUB_RUN_NUMBER is missing or invalid.');
}
const versionCode = runNumber + 2;
if (versionCode > 2_100_000_000) throw new Error('The Android version code exceeds the supported limit.');

if (process.env.UPDATE_TAURI_CONFIG === '1') {
    const configPath = new URL('../src-tauri/tauri.conf.json', import.meta.url);
    const config = JSON.parse(await readFile(configPath, 'utf8'));
    config.version = version;
    await writeFile(configPath, `${JSON.stringify(config, null, 2)}\n`, 'utf8');
}

if (process.env.GITHUB_ENV) {
    await writeFile(process.env.GITHUB_ENV, `SEMESTER_RELEASE_VERSION=${version}\nSEMESTER_RELEASE_VERSION_CODE=${versionCode}\n`, { flag: 'a' });
}

console.log(`Prepared release v${version} (Android versionCode ${versionCode}).`);
