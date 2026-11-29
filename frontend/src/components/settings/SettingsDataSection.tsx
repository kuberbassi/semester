import React from 'react';
import { Download, Shield, ShieldAlert, Upload } from 'lucide-react';
import { attendanceService } from '@/services/attendance.service';
import { useConfirm } from '@/contexts/confirm-context';
import { getErrorMessage } from '@/utils/errors';
import { HoldButton } from '@/components/react-bits/HoldButton';
import { isTauriDesktop } from '@/utils/platform';
import DesktopDriveSyncCard from './DesktopDriveSyncCard';
import DesktopUpdateCard from './DesktopUpdateCard';
import { desktopDb } from '@/services/desktopDb';
import { authService } from '@/services/auth.service';

type SettingsDataSectionProps = {
    onLogout: () => void | Promise<void>;
    onDeleteAllData: () => void | Promise<void>;
    onDeleteAccount: () => void | Promise<void>;
    showToast: (type: 'success' | 'error' | 'warning' | 'info', message: string) => void;
};

const SettingsDataSection: React.FC<SettingsDataSectionProps> = ({ onLogout, onDeleteAllData, onDeleteAccount, showToast }) => {
    const confirm = useConfirm();
    const handleExport = async () => {
        try {
            if (!isTauriDesktop()) throw new Error('Backup export is available in the installed desktop app.');
            const res = await desktopDb.exportBackupToDownloads();
            showToast('success', `Backup saved to Downloads: ${res.filename}`);
        } catch (err) {
            showToast('error', getErrorMessage(err, 'Export failed'));
        }
    };

    const handleImportFile = async (file: File) => {
        if (!isTauriDesktop()) throw new Error('Backup import is available in the installed desktop app.');
        const text = await file.text();
        const data = JSON.parse(text);
        const isConfirmed = await confirm({
            title: 'Import Backup Configuration',
            message: 'Importing this backup will replace all your current subjects, attendance logs, timetables, and courses with the backup data. Do you want to proceed?',
        });
        if (!isConfirmed) return;

        showToast('info', 'Importing data...');
        await attendanceService.importData(data);
        attendanceService.clearAllLocalCaches();
        try {
            const refreshed = await desktopDb.getProfile();
            if (refreshed) {
                authService.storeUser(refreshed);
                const sem = Number(refreshed.current_semester || refreshed.semester || 0);
                if (sem >= 1 && sem <= 8) {
                    localStorage.setItem('zenith_semester', String(sem));
                }
                const prefs = (refreshed as { preferences?: { timetable_view?: string } }).preferences;
                if (prefs?.timetable_view === 'grid' || prefs?.timetable_view === 'list') {
                    localStorage.setItem('Semester_timetable_view', prefs.timetable_view);
                }
            }
        } catch { /* reload will rehydrate */ }
        showToast('success', 'Backup imported cleanly');
        setTimeout(() => window.location.reload(), 800);
    };

    return (
        <div className="space-y-6">
            {/* Section 1: Offline Backup & Restore */}
            <div className="liquid-glass rounded-[24px] overflow-hidden">
                <div className="flex items-center gap-2.5 px-6 py-4 border-b border-on-surface/[0.08] bg-on-surface/[0.015]">
                    <span className="w-7 h-7 rounded-xl bg-primary/14 border border-primary/25 text-primary flex items-center justify-center">
                        <Shield size={14} />
                    </span>
                    <span className="font-display text-sm font-extrabold text-on-surface">Offline Backup &amp; Restore</span>
                </div>

                <div className="p-6 divide-y divide-on-surface/[0.07] space-y-4">
                    <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 last:pb-0 last:border-b-0">
                        <div className="max-w-md">
                            <h4 className="text-xs font-bold text-on-surface">Export Configuration</h4>
                            <p className="text-[11px] text-on-surface-variant/75 mt-0.5">Save your entire profile, attendance logs, and app preferences to a local JSON file.</p>
                        </div>
                        <button
                            onClick={handleExport}
                            className="no-fluid shrink-0 h-9 px-4 border border-on-surface/[0.11] bg-on-surface/[0.04] hover:bg-primary/14 hover:border-primary/35 hover:text-primary rounded-full inline-flex items-center justify-center gap-1.5 text-on-surface text-xs font-bold cursor-pointer transition-all whitespace-nowrap"
                        >
                            <Download size={13} /> Export Backup
                        </button>
                    </div>

                    <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pt-4 last:pb-0 last:border-b-0">
                        <div className="max-w-md">
                            <h4 className="text-xs font-bold text-on-surface">Import Configuration</h4>
                            <p className="text-[11px] text-on-surface-variant/75 mt-0.5">Load a previously saved backup file. This replaces your current settings and data.</p>
                        </div>
                        <label className="no-fluid shrink-0 h-9 px-4 border border-on-surface/[0.11] bg-on-surface/[0.04] hover:bg-primary/14 hover:border-primary/35 hover:text-primary rounded-full inline-flex items-center justify-center gap-1.5 text-on-surface text-xs font-bold cursor-pointer transition-all whitespace-nowrap">
                            <Upload size={13} /> Import Backup
                            <input
                                type="file"
                                className="hidden"
                                accept=".json"
                                onChange={async (e) => {
                                    const file = e.target.files?.[0];
                                    if (!file) return;
                                    try {
                                        await handleImportFile(file);
                                    } catch (err: unknown) {
                                        console.error('Import Error:', err);
                                        showToast('error', `Import failed: ${getErrorMessage(err, 'Invalid JSON')}`);
                                    } finally {
                                        e.target.value = '';
                                    }
                                }}
                            />
                        </label>
                    </div>
                </div>
            </div>

            {isTauriDesktop() && <DesktopUpdateCard showToast={showToast} />}
            {isTauriDesktop() && <DesktopDriveSyncCard showToast={showToast} />}

            {/* Section 3: Danger Zone */}
            <div className="border border-rose-500/25 rounded-[24px] overflow-hidden bg-rose-500/[0.03]">
                <div className="flex items-center gap-2.5 px-6 py-4 border-b border-rose-500/20 bg-rose-500/[0.04]">
                    <span className="w-7 h-7 rounded-xl bg-rose-500/14 border border-rose-500/25 text-rose-500 dark:text-rose-400 flex items-center justify-center">
                        <ShieldAlert size={14} />
                    </span>
                    <span className="font-display text-sm font-extrabold text-rose-500 dark:text-rose-400">Danger Zone</span>
                </div>

                <div className="p-6 divide-y divide-rose-500/12 space-y-4">
                    {!isTauriDesktop() && (
                        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 last:pb-0 last:border-b-0">
                            <div>
                                <h4 className="text-xs font-bold text-on-surface">Sign Out</h4>
                                <p className="text-[11px] text-on-surface-variant/75 mt-0.5">Sign out of your active academic profile on this device.</p>
                            </div>
                            <button
                                onClick={() => void onLogout()}
                                className="no-fluid shrink-0 h-9 px-4 rounded-full border border-on-surface/[0.12] bg-on-surface/[0.04] text-xs font-bold text-on-surface hover:bg-on-surface/[0.10] transition-all cursor-pointer"
                            >
                                Sign Out
                            </button>
                        </div>
                    )}

                    <div className={`flex flex-col sm:flex-row sm:items-center justify-between gap-4 ${isTauriDesktop() ? 'pb-4' : 'pt-4 pb-4'} last:pb-0 last:border-b-0`}>
                        <div>
                            <h4 className="text-xs font-bold text-red-500">Clear Academic Data</h4>
                            <p className="text-[11px] text-on-surface-variant/70 mt-0.5">
                                Erase all subjects, attendance logs, timetables, results, and checklists while keeping your profile, Google Drive link, and AI keys intact.
                            </p>
                        </div>
                        <HoldButton
                            variant="danger"
                            label="Hold to Clear Data"
                            completedLabel="Clearing Data..."
                            holdDuration={1500}
                            onComplete={() => void onDeleteAllData()}
                            className="shrink-0 h-9 px-4 text-xs"
                        />
                    </div>

                    <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pt-4 last:pb-0 last:border-b-0">
                        <div>
                            <h4 className="text-xs font-bold text-red-500">Factory Reset App</h4>
                            <p className="text-[11px] text-on-surface-variant/70 mt-0.5">
                                Reset your local workspace completely back to a fresh install — clears profile, academic records, Google Drive link, and saved AI keys.
                            </p>
                        </div>
                        <HoldButton
                            variant="danger"
                            label="Hold to Factory Reset"
                            completedLabel="Resetting App..."
                            holdDuration={1800}
                            onComplete={() => void onDeleteAccount()}
                            className="shrink-0 h-9 px-4 text-xs"
                        />
                    </div>
                </div>
            </div>
        </div>
    );
};

export default SettingsDataSection;

