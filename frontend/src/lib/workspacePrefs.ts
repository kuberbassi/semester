export type InstitutionMode = 'ggsipu' | 'universal';
export type GradingScale = 'cbcs10' | 'gpa4' | 'percent';

export interface WorkspacePrefs {
    institutionMode: InstitutionMode;
    gradingScale: GradingScale;
    totalSemesters: number;
}

const STORAGE_KEY = 'semester_workspace_prefs';
const EVENT_NAME = 'semester:workspace-prefs-changed';

export const DEFAULT_WORKSPACE_PREFS: WorkspacePrefs = {
    institutionMode: 'ggsipu',
    gradingScale: 'cbcs10',
    totalSemesters: 8,
};

export function loadWorkspacePrefs(): WorkspacePrefs {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (!raw) return DEFAULT_WORKSPACE_PREFS;
        const parsed = JSON.parse(raw) as Partial<WorkspacePrefs>;
        const total = Number(parsed.totalSemesters);
        return {
            institutionMode: parsed.institutionMode === 'universal' ? 'universal' : 'ggsipu',
            gradingScale:
                parsed.gradingScale === 'gpa4' || parsed.gradingScale === 'percent'
                    ? parsed.gradingScale
                    : 'cbcs10',
            totalSemesters: Number.isFinite(total) ? Math.max(4, Math.min(12, Math.round(total))) : 8,
        };
    } catch {
        return DEFAULT_WORKSPACE_PREFS;
    }
}

export function saveWorkspacePrefs(patch: Partial<WorkspacePrefs>): WorkspacePrefs {
    const next: WorkspacePrefs = {
        ...loadWorkspacePrefs(),
        ...patch,
    };
    next.totalSemesters = Math.max(4, Math.min(12, Math.round(next.totalSemesters)));
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
        window.dispatchEvent(new CustomEvent(EVENT_NAME, { detail: next }));
    } catch {
        // Ignore storage errors in restricted contexts.
    }
    return next;
}

export function getSemesterOptions(totalSemesters?: number): Array<{ value: number; label: string }> {
    const count = Math.max(4, Math.min(12, Math.round(totalSemesters ?? loadWorkspacePrefs().totalSemesters)));
    return Array.from({ length: count }, (_, idx) => ({
        value: idx + 1,
        label: `Sem ${idx + 1}`,
    }));
}

export function formatScoreForScale(cgpa10: number, scale?: GradingScale): { label: string; value: string; subtitle: string } {
    const active = scale ?? loadWorkspacePrefs().gradingScale;
    if (active === 'gpa4') {
        const gpa4 = Math.min(4, Math.max(0, (cgpa10 / 10) * 4));
        return { label: 'GPA (4.0)', value: gpa4.toFixed(2), subtitle: 'Converted from 10-point scale' };
    }
    if (active === 'percent') {
        return { label: 'Percentage', value: `${(cgpa10 * 10).toFixed(1)}%`, subtitle: '10-point equivalent' };
    }
    return { label: 'CGPA (10.0)', value: cgpa10.toFixed(2), subtitle: 'CBCS 10-point scale' };
}

export const WORKSPACE_PREFS_EVENT = EVENT_NAME;
