import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

import { AttendanceCalculator, GradeCalculator } from '../frontend/src/lib/calculationEngine.ts';
import { formatLocalDate } from '../frontend/src/lib/date.ts';
import { findSubjectForSlot, parseTimeToMinutes, sortTimetableSlots } from '../frontend/src/lib/timetable.ts';

test('next-version script validates bump arguments and prints 3-part semver', () => {
    const scriptPath = fileURLToPath(new URL('../scripts/release/next-version.mjs', import.meta.url));
    const version = execFileSync(process.execPath, [scriptPath, 'patch'], { encoding: 'utf8' }).trim();
    assert.match(version, /^\d+\.\d+\.\d+$/);
    assert.throws(() => execFileSync(process.execPath, [scriptPath, 'invalid'], { stdio: 'pipe' }));
});

test('set-version script stamps all project version files consistently', () => {
    const scriptPath = fileURLToPath(new URL('../scripts/release/set-version.mjs', import.meta.url));
    const repoRoot = fileURLToPath(new URL('..', import.meta.url));
    const sandbox = mkdtempSync(join(tmpdir(), 'semester-version-stamp-'));

    try {
        for (const rel of [
            'package.json',
            'package-lock.json',
            'frontend/package.json',
            'src-tauri/tauri.conf.json',
            'src-tauri/Cargo.toml',
            'semester-core/Cargo.toml',
            'semester-android/app/build.gradle.kts',
        ]) {
            const dest = join(sandbox, rel);
            mkdirSync(join(dest, '..'), { recursive: true });
            cpSync(join(repoRoot, rel), dest);
        }

        const out = execFileSync(process.execPath, [scriptPath, '3.2.1', '--root', sandbox], {
            encoding: 'utf8',
            env: { ...process.env, GITHUB_ENV: '' },
        });
        assert.match(out, /versionCode=3002001/);
        assert.equal(JSON.parse(readFileSync(join(sandbox, 'package.json'), 'utf8')).version, '3.2.1');
        assert.equal(JSON.parse(readFileSync(join(sandbox, 'frontend/package.json'), 'utf8')).version, '3.2.1');
        assert.equal(JSON.parse(readFileSync(join(sandbox, 'src-tauri/tauri.conf.json'), 'utf8')).version, '3.2.1');
        assert.match(readFileSync(join(sandbox, 'src-tauri/Cargo.toml'), 'utf8'), /version = "3\.2\.1"/);
        assert.match(readFileSync(join(sandbox, 'semester-core/Cargo.toml'), 'utf8'), /version = "3\.2\.1"/);
        const gradle = readFileSync(join(sandbox, 'semester-android/app/build.gradle.kts'), 'utf8');
        assert.match(gradle, /gradleProperty\("appVersion"\)\.orElse\("3\.2\.1"\)/);
        assert.match(gradle, /gradleProperty\("versionCode"\)\.orElse\("3002001"\)/);
    } finally {
        rmSync(sandbox, { recursive: true, force: true });
    }
});

test('frontend timetable helpers sort times and resolve legacy subject references', () => {
    const subjects = [
        { _id: 'subject-1', name: 'Data Structures', code: 'DS', credits: 4, semester: 2 },
        { _id: 'subject-2', name: 'Discrete Mathematics', code: 'DM', credits: 4, semester: 2 },
    ];
    assert.equal(parseTimeToMinutes('12:30 PM'), 750);
    assert.deepEqual(
        sortTimetableSlots([
            { day: 'Monday', start_time: '1:00 PM', end_time: '2:00 PM' },
            { day: 'Monday', start_time: '9:00 AM', end_time: '10:00 AM' },
        ]).map((slot) => slot.start_time),
        ['9:00 AM', '1:00 PM'],
    );
    assert.equal(findSubjectForSlot(subjects, {
        day: 'Monday', start_time: '09:00', end_time: '10:00', subjectId: 'subject-1',
    })?.code, 'DS');
    assert.equal(findSubjectForSlot(subjects, {
        day: 'Monday', start_time: '10:00', end_time: '11:00', label: 'DM',
    })?._id, 'subject-2');
    assert.equal(findSubjectForSlot(subjects, {
        day: 'Monday', start_time: '11:00', end_time: '12:00', type: 'break', label: 'DS',
    }), undefined);
});

test('attendance calculations cover zero, target, and impossible targets', () => {
    assert.equal(AttendanceCalculator.calculatePercentage(0, 0), 0);
    assert.equal(AttendanceCalculator.calculatePercentage(3, 4), 75);
    assert.equal(AttendanceCalculator.calculateDaysNeeded(7, 10, 75), 2);
    assert.equal(AttendanceCalculator.calculateDaysNeeded(9, 10, 100), Infinity);
});

test('attendance summary aggregates subjects and rounds percentage', () => {
    const summary = AttendanceCalculator.getAttendanceSummary([
        { attended: 3, total: 4 },
        { attended: 2, total: 3 },
    ]);
    assert.equal(summary.totalAttended, 5);
    assert.equal(summary.totalPossible, 7);
    assert.equal(summary.overallPercentage, 71.43);
    assert.equal(summary.status, 'Needs Attention');
});

test('grade calculations remain credit weighted', () => {
    assert.equal(GradeCalculator.calculateSGPA([
        { credits: 4, grade: 'O' },
        { credits: 2, grade: 'B' },
    ]), 52 / 6);
    assert.equal(GradeCalculator.calculateCGPA([
        [{ credits: 4, grade: 'O' }],
        [{ credits: 4, grade: 'A' }],
    ]), 9);
    assert.equal(GradeCalculator.calculateCGPA([
        [{ credits: 4, grade: 'O' }],
        [{ credits: 1, grade: 'A' }],
    ]), 9.6);
    assert.equal(GradeCalculator.calculateSGPA([{ credits: 3, grade: ' c ' }]), 5);
    assert.equal(GradeCalculator.calculateCGPA([
        [{ credits: 3, grade: 'C' }],
        [{ credits: 1, grade: 'ab' }],
    ]), 3.75);
});

test('local dates are formatted without UTC conversion', () => {
    assert.equal(formatLocalDate(new Date(2026, 0, 5, 23, 59)), '2026-01-05');
});
