import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import {
    checkForUpdate,
    downloadAndInstallUpdate,
    getAppVersion,
    getCachedUpdate,
    openExternalUrl,
    REPO_URL,
    type UpdateInfo,
    type UpdateProgress,
} from '@/services/desktopUpdater';

export function useUpdater(onToast: (msg: string) => void, autoUpdateEnabled = true) {
    const [appVersion, setAppVersion] = useState('…');
    const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
    const [checkingUpdate, setCheckingUpdate] = useState(false);
    const [installingUpdate, setInstallingUpdate] = useState(false);
    const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
    const [updateError, setUpdateError] = useState<string | null>(null);

    const onToastRef = useRef(onToast);
    onToastRef.current = onToast;
    const autoUpdateRef = useRef(autoUpdateEnabled);
    autoUpdateRef.current = autoUpdateEnabled;
    const checkingRef = useRef(checkingUpdate);
    checkingRef.current = checkingUpdate;
    const installingRef = useRef(installingUpdate);
    installingRef.current = installingUpdate;
    const lastCheckAtRef = useRef(0);

    useEffect(() => {
        void getAppVersion().then(setAppVersion).catch(() => setAppVersion('unknown'));
        void getCachedUpdate()
            .then((cached) => {
                if (cached) setUpdateInfo(cached);
            })
            .catch(() => {});

        const unlistenChecking = listen<boolean>('update-checking', (ev) => {
            const next = Boolean(ev.payload);
            checkingRef.current = next;
            setCheckingUpdate(next);
        });
        const unlistenChecked = listen<UpdateInfo>('update-checked', (ev) => {
            if (ev.payload) {
                setUpdateInfo(ev.payload);
                setUpdateError(null);
            }
        });
        const unlistenAvail = listen<UpdateInfo>('update-available', (ev) => {
            if (ev.payload) {
                setUpdateInfo(ev.payload);
                if (ev.payload.updateAvailable && !installingRef.current && !autoUpdateRef.current) {
                    onToastRef.current(`Update v${ev.payload.latestVersion} available in Settings`);
                }
            }
        });
        const unlistenInstalling = listen<boolean>('update-installing', (ev) => {
            const active = Boolean(ev.payload);
            installingRef.current = active;
            setInstallingUpdate(active);
            if (active) {
                setUpdateError(null);
                setUpdateProgress((prev) =>
                    prev ?? { stage: 'downloading', downloadedBytes: 0, totalBytes: 0, percent: 0 },
                );
            } else {
                setUpdateProgress(null);
            }
        });
        const unlistenProg = listen<UpdateProgress>('update-progress', (ev) => {
            if (ev.payload) {
                installingRef.current = true;
                setInstallingUpdate(true);
                setUpdateProgress(ev.payload);
            }
        });
        const unlistenErr = listen<string>('update-error', (ev) => {
            const msg = String(ev.payload || 'Update failed');
            installingRef.current = false;
            setInstallingUpdate(false);
            setUpdateProgress(null);
            setUpdateError(msg);
            onToastRef.current(`Update failed: ${msg}`);
        });

        return () => {
            void unlistenChecking.then((fn) => fn());
            void unlistenChecked.then((fn) => fn());
            void unlistenAvail.then((fn) => fn());
            void unlistenInstalling.then((fn) => fn());
            void unlistenProg.then((fn) => fn());
            void unlistenErr.then((fn) => fn());
        };
    }, []);

    const runInstall = async (info: UpdateInfo) => {
        if (installingRef.current) return;
        installingRef.current = true;
        setInstallingUpdate(true);
        setUpdateError(null);
        setUpdateProgress({ stage: 'downloading', downloadedBytes: 0, totalBytes: 0, percent: 0 });
        try {
            await downloadAndInstallUpdate(info);
        } catch (e) {
            const msg = String(e);
            setUpdateError(msg);
            onToastRef.current(`Update failed: ${msg}`);
            installingRef.current = false;
            setInstallingUpdate(false);
            setUpdateProgress(null);
        }
    };

    const handleCheckUpdate = async () => {
        if (checkingRef.current || installingRef.current) return;
        if (Date.now() - lastCheckAtRef.current < 2500) return;
        lastCheckAtRef.current = Date.now();
        checkingRef.current = true;
        setCheckingUpdate(true);
        setUpdateError(null);
        try {
            const info = await checkForUpdate();
            setUpdateInfo(info);
            if (info.updateAvailable && info.downloadUrl && autoUpdateRef.current) {
                onToastRef.current(`Installing Semester v${info.latestVersion}…`);
                checkingRef.current = false;
                setCheckingUpdate(false);
                await runInstall(info);
                return;
            }
            onToastRef.current(
                info.updateAvailable
                    ? `Semester v${info.latestVersion} is available`
                    : `You are up to date (v${info.currentVersion})`,
            );
        } catch (e) {
            const msg = String(e);
            setUpdateError(msg);
            onToastRef.current(msg);
        } finally {
            checkingRef.current = false;
            setCheckingUpdate(false);
        }
    };

    const handleInstallUpdate = async () => {
        if (!updateInfo || installingRef.current) return;
        await runInstall(updateInfo);
    };

    const handleOpenGitHub = async (url = REPO_URL) => {
        try {
            await openExternalUrl(url);
        } catch (e) {
            onToastRef.current(String(e));
        }
    };

    return {
        appVersion,
        updateInfo,
        checkingUpdate,
        installingUpdate,
        updateProgress,
        updateError,
        handleCheckUpdate,
        handleInstallUpdate,
        handleOpenGitHub,
    };
}
