import React, { useCallback, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { AlertTriangle, CheckCircle2, Download, ExternalLink, Power, RefreshCw, ShieldCheck } from 'lucide-react';
import { useUpdater } from '@/hooks/useUpdater';
import {
    getAutostartEnabled,
    getAutoUpdateEnabled,
    REPO_URL,
    setAutostartEnabled,
    setAutoUpdateEnabled,
} from '@/services/desktopUpdater';
import { getErrorMessage } from '@/utils/errors';

type Props = {
    showToast: (type: 'success' | 'error' | 'warning' | 'info', message: string) => void;
};

const DesktopUpdateCard: React.FC<Props> = ({ showToast }) => {
    const [autoUpdate, setAutoUpdate] = useState(true);
    const [autostart, setAutostart] = useState(true);
    const [savingPref, setSavingPref] = useState<'auto_update' | 'autostart' | null>(null);

    const handleToast = useCallback((message: string) => {
        const lower = message.toLowerCase();
        const type = lower.includes('fail') || lower.includes('error') ? 'error' : 'info';
        showToast(type, message);
    }, [showToast]);

    const {
        appVersion,
        updateInfo,
        checkingUpdate,
        installingUpdate,
        updateProgress,
        updateError,
        handleCheckUpdate,
        handleInstallUpdate,
        handleOpenGitHub,
    } = useUpdater(handleToast, autoUpdate);

    useEffect(() => {
        void getAutoUpdateEnabled().then(setAutoUpdate).catch(() => {});
        void getAutostartEnabled().then(setAutostart).catch(() => {});

        const unlisten = listen<{ auto_update?: boolean; launch_at_startup?: boolean }>('settings-changed', (ev) => {
            if (typeof ev.payload?.auto_update === 'boolean') setAutoUpdate(ev.payload.auto_update);
            if (typeof ev.payload?.launch_at_startup === 'boolean') setAutostart(ev.payload.launch_at_startup);
        });
        return () => {
            void unlisten.then((fn) => fn());
        };
    }, []);

    const toggleAutoUpdate = async () => {
        const next = !autoUpdate;
        setSavingPref('auto_update');
        setAutoUpdate(next);
        try {
            await setAutoUpdateEnabled(next);
        } catch (err) {
            setAutoUpdate(!next);
            showToast('error', getErrorMessage(err, 'Could not update auto-update setting.'));
        } finally {
            setSavingPref(null);
        }
    };

    const toggleAutostart = async () => {
        const next = !autostart;
        setSavingPref('autostart');
        setAutostart(next);
        try {
            await setAutostartEnabled(next);
        } catch (err) {
            setAutostart(!next);
            showToast('error', getErrorMessage(err, 'Could not update startup setting.'));
        } finally {
            setSavingPref(null);
        }
    };

    const progressStageLabel = updateProgress?.stage === 'verifying'
        ? 'Verifying SHA-256 checksum…'
        : updateProgress?.stage === 'launching'
            ? 'Applying update and restarting Semester…'
            : `Downloading update… ${updateProgress?.percent ?? 0}%`;

    const statusTitle = updateInfo?.updateAvailable
        ? `Version ${updateInfo.latestVersion} available`
        : 'GitHub release channel';

    const statusMessage = updateError
        ? updateError
        : updateInfo?.updateAvailable
            ? (autoUpdate ? 'Ready to install silently (preserves your local data).' : 'Download and install when ready.')
            : updateInfo
                ? `You’re up to date · v${updateInfo.currentVersion}`
                : 'Checks automatically 10 seconds after launch and every 6 hours.';

    return (
        <section className="liquid-glass rounded-[24px] overflow-hidden" aria-labelledby="desktop-updates-title">
            <header className="flex items-center justify-between gap-2.5 px-6 py-4 border-b border-on-surface/[0.08] bg-on-surface/[0.015]">
                <div className="flex items-center gap-2.5">
                    <span className="w-7 h-7 rounded-xl bg-primary/14 border border-primary/25 text-primary flex items-center justify-center">
                        <Download size={14} />
                    </span>
                    <div>
                        <h3 id="desktop-updates-title" className="font-display text-sm font-extrabold text-on-surface">Updates &amp; startup</h3>
                        <p className="text-[10px] text-on-surface-variant">Installed version v{appVersion}</p>
                    </div>
                </div>
                <div className="flex items-center gap-2">
                    <button
                        type="button"
                        onClick={() => void handleOpenGitHub(REPO_URL)}
                        className="no-fluid h-8 px-3 rounded-full border border-on-surface/[0.10] bg-on-surface/[0.04] hover:border-primary/35 hover:text-primary inline-flex items-center gap-1.5 text-[11px] font-bold text-on-surface-variant cursor-pointer transition-all"
                    >
                        <ExternalLink size={12} /> GitHub
                    </button>
                    <button
                        type="button"
                        onClick={() => void handleOpenGitHub(updateInfo?.releaseUrl || REPO_URL)}
                        className="no-fluid h-8 px-3 rounded-full border border-on-surface/[0.10] bg-on-surface/[0.04] hover:border-primary/35 hover:text-primary inline-flex items-center gap-1.5 text-[11px] font-bold text-on-surface-variant cursor-pointer transition-all"
                    >
                        <ExternalLink size={12} /> Releases
                    </button>
                </div>
            </header>

            <div className="p-6 space-y-5">
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
                    <div className="max-w-xl flex gap-2.5">
                        {updateInfo?.updateAvailable ? (
                            <Download size={16} className="mt-0.5 text-primary shrink-0" />
                        ) : updateError ? (
                            <AlertTriangle size={16} className="mt-0.5 text-amber-400 shrink-0" />
                        ) : updateInfo ? (
                            <CheckCircle2 size={16} className="mt-0.5 text-emerald-400 shrink-0" />
                        ) : (
                            <ShieldCheck size={16} className="mt-0.5 text-primary shrink-0" />
                        )}
                        <div>
                            <p className="text-xs font-bold text-on-surface">{statusTitle}</p>
                            <p className="text-[11px] leading-relaxed text-on-surface-variant/80 mt-0.5">{statusMessage}</p>
                            {updateInfo?.updateAvailable && updateInfo.notes && (
                                <p className="text-[11px] leading-relaxed text-on-surface-variant mt-2 whitespace-pre-line">{updateInfo.notes.slice(0, 1200)}</p>
                            )}
                        </div>
                    </div>

                    <div className="flex gap-2 shrink-0">
                        <button
                            type="button"
                            onClick={() => void handleCheckUpdate()}
                            disabled={checkingUpdate || installingUpdate}
                            className="no-fluid h-9 px-4 border border-on-surface/[0.11] bg-on-surface/[0.04] hover:bg-primary/14 hover:border-primary/35 hover:text-primary rounded-full inline-flex items-center justify-center gap-1.5 text-on-surface text-xs font-bold cursor-pointer transition-all disabled:opacity-50 disabled:cursor-wait"
                        >
                            <RefreshCw size={13} className={checkingUpdate ? 'animate-spin' : ''} /> {checkingUpdate ? 'Checking…' : 'Check now'}
                        </button>
                        {updateInfo?.updateAvailable && updateInfo.downloadUrl && (
                            <button
                                type="button"
                                onClick={() => void handleInstallUpdate()}
                                disabled={checkingUpdate || installingUpdate}
                                className="no-fluid h-9 px-4 bg-primary hover:bg-primary/90 text-white rounded-full inline-flex items-center justify-center gap-1.5 text-xs font-bold cursor-pointer transition-all disabled:opacity-50 disabled:cursor-wait"
                            >
                                <Download size={13} /> {installingUpdate ? 'Installing…' : 'Install & restart'}
                            </button>
                        )}
                    </div>
                </div>

                {installingUpdate && (
                    <div className="space-y-1.5" role="status" aria-live="polite">
                        <div className="h-1.5 rounded-full overflow-hidden bg-on-surface/[0.08]">
                            <div
                                className="h-full rounded-full bg-primary transition-[width]"
                                style={{ width: `${Math.max(4, updateProgress?.percent ?? 0)}%` }}
                            />
                        </div>
                        <p className="text-[10px] text-on-surface-variant">{progressStageLabel}</p>
                    </div>
                )}

                <div className="border-t border-on-surface/[0.07] pt-4 divide-y divide-on-surface/[0.06] space-y-3">
                    <label className="flex items-center justify-between gap-4 cursor-pointer">
                        <div className="flex items-start gap-2.5">
                            <ShieldCheck size={14} className="mt-0.5 text-primary shrink-0" />
                            <div>
                                <p className="text-xs font-bold text-on-surface">Automatic silent updates</p>
                                <p className="text-[11px] text-on-surface-variant/75">Downloads, verifies SHA-256, installs per-user without UAC prompts, and relaunches.</p>
                            </div>
                        </div>
                        <button
                            type="button"
                            role="switch"
                            aria-checked={autoUpdate}
                            disabled={savingPref === 'auto_update'}
                            onClick={() => void toggleAutoUpdate()}
                            className={`no-fluid relative inline-flex h-6 w-11 shrink-0 rounded-full border transition-colors cursor-pointer disabled:opacity-60 ${autoUpdate ? 'bg-primary border-primary' : 'bg-on-surface/[0.12] border-on-surface/[0.16]'}`}
                        >
                            <span className={`pointer-events-none inline-block h-4 w-4 rounded-full bg-white shadow transform transition-transform mt-[3px] ${autoUpdate ? 'translate-x-[22px]' : 'translate-x-[3px]'}`} />
                        </button>
                    </label>

                    <label className="flex items-center justify-between gap-4 pt-3 cursor-pointer">
                        <div className="flex items-start gap-2.5">
                            <Power size={14} className="mt-0.5 text-primary shrink-0" />
                            <div>
                                <p className="text-xs font-bold text-on-surface">Launch at login</p>
                                <p className="text-[11px] text-on-surface-variant/75">Starts Semester minimized to the system tray with <code className="font-mono">--autostart</code> and checks for updates.</p>
                            </div>
                        </div>
                        <button
                            type="button"
                            role="switch"
                            aria-checked={autostart}
                            disabled={savingPref === 'autostart'}
                            onClick={() => void toggleAutostart()}
                            className={`no-fluid relative inline-flex h-6 w-11 shrink-0 rounded-full border transition-colors cursor-pointer disabled:opacity-60 ${autostart ? 'bg-primary border-primary' : 'bg-on-surface/[0.12] border-on-surface/[0.16]'}`}
                        >
                            <span className={`pointer-events-none inline-block h-4 w-4 rounded-full bg-white shadow transform transition-transform mt-[3px] ${autostart ? 'translate-x-[22px]' : 'translate-x-[3px]'}`} />
                        </button>
                    </label>

                    <div className="pt-3 flex flex-wrap items-center justify-between gap-2 text-[11px] text-on-surface-variant/80">
                        <span>Built by <strong className="text-on-surface font-semibold">Kuber Bassi</strong></span>
                        <div className="flex flex-wrap items-center gap-3">
                            <button
                                type="button"
                                onClick={() => void handleOpenGitHub(REPO_URL)}
                                className="hover:text-primary transition-colors cursor-pointer font-medium"
                            >
                                GitHub
                            </button>
                            <button
                                type="button"
                                onClick={() => void handleOpenGitHub('https://kuberbassi.com')}
                                className="hover:text-primary transition-colors cursor-pointer"
                            >
                                kuberbassi.com
                            </button>
                            <button
                                type="button"
                                onClick={() => void handleOpenGitHub('mailto:me@kuberbassi.com')}
                                className="hover:text-primary transition-colors cursor-pointer"
                            >
                                me@kuberbassi.com
                            </button>
                        </div>
                    </div>
                </div>
            </div>
        </section>
    );
};

export default DesktopUpdateCard;
