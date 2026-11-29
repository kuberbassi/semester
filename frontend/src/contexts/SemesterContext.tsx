import React, { useState, type ReactNode } from 'react';
import { authService } from '@/services/auth.service';
import { useAuth } from '@/contexts/auth-context';
import api from '@/services/api';
import { isTauriDesktop } from '@/utils/platform';
import { SemesterContext } from './semester-context';

export const SemesterProvider: React.FC<{ children: ReactNode }> = ({ children }) => {
    const { user } = useAuth();
    const [semesterOverride, setSemesterOverride] = useState<number | null>(() => {
        const saved = localStorage.getItem('zenith_semester');
        if (saved) {
            const parsed = parseInt(saved, 10);
            if (!isNaN(parsed) && parsed >= 1 && parsed <= 8) return parsed;
        }
        return null;
    });
    const storedUser = authService.getStoredUser();
    const profileSemester = user?.current_semester || user?.semester
        || storedUser?.current_semester || storedUser?.semester;
    const currentSemester = semesterOverride
        ?? (profileSemester && profileSemester >= 1 && profileSemester <= 8 ? profileSemester : 5);

    const setCurrentSemester = (semester: number) => {
        setSemesterOverride(semester);
        localStorage.setItem('zenith_semester', semester.toString());
        if (!isTauriDesktop()) {
            api.post('/api/profile/preferences', { last_semester: semester }).catch(() => {});
        }
    };

    return (
        <SemesterContext.Provider value={{ currentSemester, setCurrentSemester }}>
            {children}
        </SemesterContext.Provider>
    );
};
