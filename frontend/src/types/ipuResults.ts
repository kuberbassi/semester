export type ResultNumber = number | string | null | undefined;

export interface IpuResultSubject {
    name?: string;
    subject_name?: string;
    subject_code?: string;
    code?: string;
    grade?: string;
    credits?: ResultNumber;
    grade_point?: ResultNumber;
    is_pending?: boolean;
    internal?: ResultNumber;
    external?: ResultNumber;
    internal_theory?: ResultNumber;
    external_theory?: ResultNumber;
    internal_practical?: ResultNumber;
    external_practical?: ResultNumber;
    total_marks?: ResultNumber;
    marks?: ResultNumber;
    max_marks?: ResultNumber;
    declared_date?: string | null;
    exam_session?: string | null;
    credit_source?: string;
    _semester?: ResultNumber;
}

export interface IpuSemesterResult {
    semester?: ResultNumber;
    semester_num?: ResultNumber;
    semester_label?: string;
    sgpa?: ResultNumber;
    cgpa?: ResultNumber;
    cumulative_cgpa?: ResultNumber;
    total_credits?: ResultNumber;
    total_marks?: ResultNumber;
    max_marks?: ResultNumber;
    subjects: IpuResultSubject[];
}

export interface IpuResultsData {
    semesters: IpuSemesterResult[];
    cgpa?: ResultNumber;
    creditsSyncedCount?: number;
    enrollment_number?: string;
    last_updated?: string | null;
    student_info?: Record<string, unknown>;
}

export interface IpuResultMetrics {
    cgpa?: number;
    sgpa?: number;
    totalCredits?: number;
    totalGradePoints?: number;
    totalSubjects?: number;
    creditsSyncedCount?: number;
    totalMarks?: number;
    totalMaxMarks?: number;
    passRate?: number;
}

export interface IpuStudentProfile {
    name?: string;
    roll_no?: string;
    father?: string;
    mother?: string;
    gender?: string;
    email?: string;
    phone?: string;
    batch?: string;
    admission_year?: string;
    institution?: string;
    programme?: string;
}

export interface IpuSemesterMeta {
    declaredDate: string | null;
    examSession: string | null;
}
