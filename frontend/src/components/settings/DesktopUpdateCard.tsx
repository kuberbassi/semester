import React, { useCallback, useEffect, useRef, useState } from 'react';
import { AlertTriangle, CheckCircle2, Download, RefreshCw, ShieldCheck } from 'lucide-react';
import { getVersion } from '@tauri-apps/api/app';
import { getCachedDesktopUpdate, checkDesktopUpdate, installDesktopUpdate, isDesktopUpdateCheckDue, isDesktopReleaseFeedUnavailable } from '@/services/desktopUpdater';
import type { Update } from '@tauri-apps/plugin-updater';
import { getErrorMessage } from '@/utils/errors';

type Props = {
    showToast: (type: 'success' | 'error' | 'warning' | 'info', message: string) => void;
};

const DesktopUpdateCard: React.FC<Props> = ({ showToast }) => {
    const automaticCheckStarted = useRef(false);
    const [update, setUpdate] = useState<Update | null>(() => getCachedDesktopUpdate());
    const [installedVersion, setInstalledVersion] = useState('…');
    const [checking, setChecking] = useState(false);
    const [installing, setInstalling] = useState(false);
    const [progress, setProgress] = useState<number | null>(null);
    const [message, setMessage] = useState('Checks for stable releases automatically once a day.');

    useEffect(() => {
        let active = true;
        void getVersion().then((version) => { if (active) setInstalledVersion(version); }).catch(() => { if (active) setInstalledVersion('unknown'); });
        return () => { active = false; };
    }, []);

    const checkNow = useCallback(async (automatic = false) => {
        if (checking || installing) return;
        setChecking(true);
        if (!automatic) setMessage('Checking the signed Semester release…');
        try {
            const available = await checkDesktopUpdate(!automatic);
            setUpdate(available);
            const versionLabel = installedVersion && installedVersion !== '…' ? ` · v${installedVersion}` : '';
            setMessage(available ? `Version ${available.version} is ready.` : `You’re up to date${versionLabel}`);
            if (available && !automatic) showToast('info', `Semester ${available.version} is available.`);
        } catch (error) {
            const detail = getErrorMessage(error, 'Could not check for updates.');
            const releaseFeedUnavailable = isDesktopReleaseFeedUnavailable(error);
            const friendlyMessage = releaseFeedUnavailable
                ? 'The signed Windows update manifest is missing or invalid. Your installed version and local data are safe; retry after a signed release is published.'
                : automatic ? 'Could not check while offline. You can retry here.' : detail;
            setMessage(friendlyMessage);
            if (!automatic) showToast(releaseFeedUnavailable ? 'info' : 'error', friendlyMessage);
        } finally {
            setChecking(false);
        }
    }, [checking, installing, installedVersion, showToast]);

    useEffect(() => {
        if (automaticCheckStarted.current || !isDesktopUpdateCheckDue()) return;
        automaticCheckStarted.current = true;
        void checkNow(true);
    }, [checkNow]);

    const install = async () => {
        if (!update || installing) return;
        setInstalling(true);
        setProgress(0);
        setMessage(`Downloading and verifying version ${update.version}…`);
        try {
            let contentLength = 0;
            let downloaded = 0;
            await installDesktopUpdate(update, (event) => {
                if (event.event === 'Started') {
                    contentLength = event.data.contentLength ?? 0;
                    downloaded = 0;
                    setProgress(contentLength > 0 ? 0 : null);
                } else if (event.event === 'Progress') {
                    downloaded += event.data.chunkLength;
                    if (contentLength > 0) setProgress(Math.min(100, (downloaded / contentLength) * 100));
                }
            });
        } catch (error) {
            setInstalling(false);
            setProgress(null);
            setMessage(getErrorMessage(error, 'The update could not be installed. Your current version is still available.'));
            showToast('error', getErrorMessage(error, 'Update installation failed.'));
        }
    };

    return (
        <section className="liquid-glass rounded-[24px] overflow-hidden" aria-labelledby="desktop-updates-title">
            <header className="flex items-center gap-2.5 px-6 py-4 border-b border-on-surface/[0.08] bg-on-surface/[0.015]">
                <span className="w-7 h-7 rounded-xl bg-primary/14 border border-primary/25 text-primary flex items-center justify-center">
                    <Download size={14} />
                </span>
                <div>
                    <h3 id="desktop-updates-title" className="font-display text-sm font-extrabold text-on-surface">Semester updates</h3>
                    <p className="text-[10px] text-on-surface-variant">Installed version {installedVersion}</p>
                </div>
            </header>

            <div className="p-6 space-y-4">
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
                    <div className="max-w-xl flex gap-2.5">
                        {update ? <Download size={16} className="mt-0.5 text-primary shrink-0" /> : message.startsWith('You’re up to date') ? <CheckCircle2 size={16} className="mt-0.5 text-emerald-400 shrink-0" /> : <ShieldCheck size={16} className="mt-0.5 text-primary shrink-0" />}
                        <div>
                            <p className="text-xs font-bold text-on-surface">{update ? `Version ${update.version} available` : 'Secure release channel'}</p>
                            <p className="text-[11px] leading-relaxed text-on-surface-variant/80 mt-0.5">{message}</p>
                            {update?.body && <p className="text-[11px] leading-relaxed text-on-surface-variant mt-2 whitespace-pre-line">{update.body.slice(0, 1200)}</p>}
                        </div>
                    </div>

                    <div className="flex gap-2 shrink-0">
                        <button
                            type="button"
                            onClick={() => void checkNow()}
                            disabled={checking || installing}
                            className="no-fluid h-9 px-4 border border-on-surface/[0.11] bg-on-surface/[0.04] hover:bg-primary/14 hover:border-primary/35 hover:text-primary rounded-full inline-flex items-center justify-center gap-1.5 text-on-surface text-xs font-bold cursor-pointer transition-all disabled:opacity-50 disabled:cursor-wait"
                        >
                            <RefreshCw size={13} className={checking ? 'animate-spin' : ''} /> {checking ? 'Checking…' : 'Check now'}
                        </button>
                        {update && (
                            <button
                                type="button"
                                onClick={() => void install()}
                                disabled={checking || installing}
                                className="no-fluid h-9 px-4 bg-primary hover:bg-primary/90 text-white rounded-full inline-flex items-center justify-center gap-1.5 text-xs font-bold cursor-pointer transition-all disabled:opacity-50 disabled:cursor-wait"
                            >
                                <Download size={13} /> {installing ? 'Installing…' : 'Install & restart'}
                            </button>
                        )}
                    </div>
                </div>

                {installing && (
                    <div className="space-y-1.5" role="status" aria-live="polite">
                        <div className="h-1.5 rounded-full overflow-hidden bg-on-surface/[0.08]">
                            {progress === null
                                ? <div className="h-full w-1/3 rounded-full bg-primary animate-pulse" />
                                : <div className="h-full rounded-full bg-primary transition-[width]" style={{ width: `${progress}%` }} />}
                        </div>
                        <p className="text-[10px] text-on-surface-variant">Verifying the signed package, then restarting Semester…</p>
                    </div>
                )}

                {message.toLowerCase().includes('failed') && (
                    <p className="flex items-center gap-1.5 text-[10px] text-amber-400"><AlertTriangle size={12} /> Your local academic data is stored separately from the installer.</p>
                )}
            </div>
        </section>
    );
};

export default DesktopUpdateCard;
