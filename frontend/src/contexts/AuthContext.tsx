import React, { useEffect, useState, type ReactNode } from 'react';
import type { User } from '@/types';
import { authService } from '@/services/auth.service';
import { AuthContext, type AuthContextValue } from './auth-context';
import { isDevTestMode, DEV_TEST_USER, enableDevTestMode, disableDevTestMode } from '@/utils/devTestData';
import { isTauriDesktop } from '@/utils/platform';
import { desktopDb } from '@/services/desktopDb';

const DESKTOP_ENTERED_KEY = 'semester_desktop_entered';

export const AuthProvider: React.FC<{ children: ReactNode }> = ({ children }) => {
    const [user, setUser] = useState<User | null>(null);
    const [loading, setLoading] = useState(true);

    useEffect(() => {
        const initAuth = async () => {
            if (isTauriDesktop()) {
                try {
                    if (localStorage.getItem(DESKTOP_ENTERED_KEY) === '1') {
                        const profile = await desktopDb.getProfile();
                        setUser(profile);
                        authService.storeUser(profile);
                        if (profile.current_semester && !localStorage.getItem('zenith_semester')) {
                            localStorage.setItem('zenith_semester', String(profile.current_semester));
                        }
                    }
                } catch (err) {
                    console.error('Failed to load local profile', err);
                } finally {
                    setLoading(false);
                }
                return;
            }

            if (isDevTestMode()) {
                const storedDev = authService.getStoredUser();
                const devUser = storedDev && (storedDev._id === 'dev-test-user-id' || storedDev.email === 'dev@semester.app')
                    ? { ...DEV_TEST_USER, ...storedDev }
                    : DEV_TEST_USER;
                authService.storeUser(devUser);
                setUser(devUser);
            }
            setLoading(false);
        };

        void initAuth();
    }, []);

    const loginAsDevTestUser = () => {
        enableDevTestMode();
        const stored = authService.getStoredUser();
        const devUser = stored && (stored._id === 'dev-test-user-id' || stored.email === 'dev@semester.app')
            ? { ...DEV_TEST_USER, ...stored }
            : DEV_TEST_USER;
        authService.storeUser(devUser);
        if (!localStorage.getItem('zenith_semester') && devUser.current_semester) {
            localStorage.setItem('zenith_semester', String(devUser.current_semester));
        }
        setUser(devUser);
        setLoading(false);
    };

    const enterLocalWorkspace = async () => {
        const profile = await desktopDb.getProfile();
        localStorage.setItem(DESKTOP_ENTERED_KEY, '1');
        authService.storeUser(profile);
        setUser(profile);
    };

    const loginWithGoogleDesktop = async () => {
        const res = await desktopDb.googleOAuthConnect();
        const profile = await desktopDb.getProfile();
        localStorage.setItem(DESKTOP_ENTERED_KEY, '1');
        const merged = { ...profile, ...(res?.user || {}) } as User;
        authService.storeUser(merged);
        setUser(merged);
    };

    const logout = async () => {
        if (isTauriDesktop()) {
            localStorage.removeItem(DESKTOP_ENTERED_KEY);
            setUser(null);
            window.location.replace('/');
            return;
        }
        if (isDevTestMode()) disableDevTestMode();
        authService.clearLocalSession();
        setUser(null);
        window.location.replace('/');
    };

    const value: AuthContextValue = {
        user,
        isAuthenticated: !!user,
        loading,
        loginWithGoogleDesktop,
        enterLocalWorkspace,
        loginAsDevTestUser: isTauriDesktop() ? undefined : loginAsDevTestUser,
        logout,
        setUser,
    };

    return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
};
