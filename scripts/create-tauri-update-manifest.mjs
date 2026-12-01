import { readFile, readdir, writeFile } from 'node:fs/promises';
import { join, basename } from 'node:path';

const root = process.argv[2];
const version = process.env.SEMESTER_RELEASE_VERSION;
if (!root || !version) throw new Error('Usage: node create-tauri-update-manifest.mjs <release-assets-dir> with SEMESTER_RELEASE_VERSION.');
const tag = process.env.GITHUB_REF_TYPE === 'tag'
    ? process.env.GITHUB_REF_NAME
    : `v${version}`;
if (!tag || tag.replace(/^(?:semester-)?v/, '') !== version) {
    throw new Error(`The release tag ${tag || '(missing)'} does not match version ${version}.`);
}

async function walk(dir) {
    const entries = await readdir(dir, { withFileTypes: true });
    const paths = await Promise.all(entries.map((entry) => {
        const path = join(dir, entry.name);
        return entry.isDirectory() ? walk(path) : [path];
    }));
    return paths.flat();
}

const files = await walk(root);
const bundles = files.filter((path) => /-setup\.exe$/i.test(basename(path)));
if (bundles.length !== 1) throw new Error(`Expected one Windows NSIS setup executable, found ${bundles.length}.`);
const bundlePath = bundles[0];
const assetName = basename(bundlePath);
if (!assetName.includes(`_${version}_`)) {
    throw new Error(`The Windows bundle version in ${assetName} does not match the requested release ${version}.`);
}
const signaturePath = `${bundlePath}.sig`;
const signature = (await readFile(signaturePath, 'utf8')).trim();
if (!signature) throw new Error('The Tauri updater signature is empty.');

const manifest = {
    version,
    notes: `Semester ${version} release.`,
    pub_date: new Date().toISOString(),
    platforms: {
        'windows-x86_64': {
            signature,
            url: `https://github.com/kuberbassi/semester/releases/download/${tag}/${assetName}`,
        },
    },
};
await writeFile(join(root, 'latest.json'), `${JSON.stringify(manifest, null, 2)}\n`, 'utf8');
console.log(`Generated signed Windows updater metadata for ${tag}.`);
