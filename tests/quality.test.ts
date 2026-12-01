import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

import { AttendanceCalculator, GradeCalculator } from '../frontend/src/lib/calculationEngine.ts';
import { formatLocalDate } from '../frontend/src/lib/date.ts';
import { findSubjectForSlot, parseTimeToMinutes, sortTimetableSlots } from '../frontend/src/lib/timetable.ts';

test('release version script accepts both supported tag prefixes', () => {
    const scriptPath = fileURLToPath(new URL('../scripts/prepare-release-version.mjs', import.meta.url));

    for (const [tag, version] of [['v1.2.3', '1.2.3'], ['semester-v1.2.3', '1.2.3']]) {
        const output = execFileSync(process.execPath, [scriptPath], {
            encoding: 'utf8',
            env: {
                ...process.env,
                GITHUB_REF_TYPE: 'tag',
                GITHUB_REF_NAME: tag,
                GITHUB_RUN_NUMBER: '1',
                GITHUB_ENV: '',
            },
        });
        assert.equal(output.trim(), `Prepared release v${version} (Android versionCode 3).`);
    }
});

test('Tauri updater manifest uses the actual release tag', () => {
    const scriptPath = fileURLToPath(new URL('../scripts/create-tauri-update-manifest.mjs', import.meta.url));
    const releaseAssets = mkdtempSync(join(tmpdir(), 'semester-release-assets-'));
    const installerName = 'Semester_1.2.3_x64-setup.exe';

    try {
        writeFileSync(join(releaseAssets, installerName), 'installer');
        writeFileSync(join(releaseAssets, `${installerName}.sig`), 'test-signature');

        for (const [refType, refName, expectedTag] of [
            ['tag', 'semester-v1.2.3', 'semester-v1.2.3'],
            ['branch', 'main', 'v1.2.3'],
        ]) {
            execFileSync(process.execPath, [scriptPath, releaseAssets], {
                encoding: 'utf8',
                env: {
                    ...process.env,
                    SEMESTER_RELEASE_VERSION: '1.2.3',
                    GITHUB_REF_TYPE: refType,
                    GITHUB_REF_NAME: refName,
                },
            });
            const manifest = JSON.parse(readFileSync(join(releaseAssets, 'latest.json'), 'utf8'));
            assert.equal(
                manifest.platforms['windows-x86_64'].url,
                `https://github.com/kuberbassi/semester/releases/download/${expectedTag}/${installerName}`,
            );
        }
    } finally {
        rmSync(releaseAssets, { recursive: true, force: true });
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
