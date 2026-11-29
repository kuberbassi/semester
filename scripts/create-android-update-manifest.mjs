import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';

const [apkPath, outputPath] = process.argv.slice(2);
const version = process.env.SEMESTER_RELEASE_VERSION;
const versionCode = Number.parseInt(process.env.SEMESTER_RELEASE_VERSION_CODE ?? '', 10);
if (!apkPath || !outputPath || !version || !Number.isSafeInteger(versionCode) || versionCode <= 0) {
    throw new Error('Usage: node create-android-update-manifest.mjs <apk> <output> with release version environment values.');
}

const apk = await readFile(apkPath);
if (apk.length === 0) throw new Error('Refusing to publish an empty APK.');
const sha256 = createHash('sha256').update(apk).digest('hex');
const manifest = {
    version,
    version_code: versionCode,
    url: 'https://github.com/kuberbassi/semester/releases/latest/download/Semester-android.apk',
    sha256,
    notes: `Semester ${version} release.`,
};
await writeFile(outputPath, `${JSON.stringify(manifest, null, 2)}\n`, 'utf8');
console.log(`Generated Android update metadata for v${version}.`);
