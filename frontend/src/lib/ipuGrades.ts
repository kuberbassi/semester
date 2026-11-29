/** Official GGSIPU Ordinance 11 (CBCS 10-Point Grading Scale). */
export const IPU_GRADE_POINTS: Record<string, number> = {
    O: 10,
    'A+': 9,
    A: 8,
    'B+': 7,
    B: 6,
    C: 5,
    'C+': 5,
    P: 4,
    F: 0,
    AB: 0,
    I: 0,
};

/** Normalize university grades before looking up their official point value. */
export function getIpuGradePoints(grade: unknown): number {
    const normalized = String(grade ?? '').trim().toUpperCase();
    return IPU_GRADE_POINTS[normalized] ?? 0;
}
