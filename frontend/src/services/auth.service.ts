import type { User } from '@/types';
import { attendanceService } from './attendance.service';

/** Local identity helpers for the installed app and the browser-only UI preview. */
export const authService = {
    clearLocalSession: (): void => {
        attendanceService.clearAllLocalCaches();
        localStorage.removeItem('user');
    },

    isAuthenticated: (): boolean => Boolean(localStorage.getItem('user')),

    getStoredUser: (): User | null => {
        const userStr = localStorage.getItem('user');
        if (!userStr) return null;
        try {
            return JSON.parse(userStr) as User;
        } catch {
            return null;
        }
    },

    storeUser: (user: User): void => {
        localStorage.setItem('user', JSON.stringify(user));
    },
};
