import { tauriInvoke } from './desktopDb';

export interface UpdateInfo {
    currentVersion: string;
    latestVersion: string;
    updateAvailable: boolean;
    releaseUrl: string;
    downloadUrl: string | null;
    assetName: string | null;
    assetSize: number;
    sha256Digest: string | null;
    notes: string;
}

export interface UpdateProgress {
    stage: 'downloading' | 'verifying' | 'launching' | string;
    downloadedBytes: number;
    totalBytes: number;
    percent: number;
}

export const REPO_URL = 'https://github.com/kuberbassi/semester';

export const getAppVersion = () => tauriInvoke<string>('get_app_version');
export const getCachedUpdate = () => tauriInvoke<UpdateInfo | null>('get_cached_update');
export const checkForUpdate = () => tauriInvoke<UpdateInfo>('check_for_update');
export const downloadAndInstallUpdate = (info: UpdateInfo) =>
    tauriInvoke<void>('download_and_install_update', { info });
export const getAutostartEnabled = () => tauriInvoke<boolean>('get_autostart_enabled');
export const setAutostartEnabled = (enabled: boolean) =>
    tauriInvoke<boolean>('set_autostart_enabled', { enabled });
export const getAutoUpdateEnabled = () => tauriInvoke<boolean>('get_auto_update_enabled');
export const setAutoUpdateEnabled = (enabled: boolean) =>
    tauriInvoke<boolean>('set_auto_update_enabled', { enabled });
export const openExternalUrl = (url: string) => tauriInvoke<void>('open_external_url', { url });
