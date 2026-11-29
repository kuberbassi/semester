import { check, type Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';

const LAST_CHECK_KEY = 'semester.desktopUpdate.lastSuccessfulCheck';
const AVAILABLE_VERSION_KEY = 'semester.desktopUpdate.availableVersion';
const LAST_INVALID_FEED_CHECK_KEY = 'semester.desktopUpdate.lastInvalidFeedCheck';
const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;
const INVALID_FEED_RETRY_MS = 10 * 60 * 1000;

let pendingCheck: Promise<Update | null> | null = null;
let latestAvailable: Update | null = null;

export function isDesktopUpdateCheckDue(now = Date.now()): boolean {
    try {
        const lastInvalidFeedCheck = Number(localStorage.getItem(LAST_INVALID_FEED_CHECK_KEY));
        if (Number.isFinite(lastInvalidFeedCheck) && lastInvalidFeedCheck > 0 && now >= lastInvalidFeedCheck && now - lastInvalidFeedCheck < INVALID_FEED_RETRY_MS) {
            return false;
        }
        const lastCheck = Number(localStorage.getItem(LAST_CHECK_KEY));
        return Boolean(localStorage.getItem(AVAILABLE_VERSION_KEY)) || !Number.isFinite(lastCheck) || lastCheck <= 0 || now < lastCheck || now - lastCheck >= CHECK_INTERVAL_MS;
    } catch {
        return true;
    }
}

export function getCachedDesktopUpdate(): Update | null {
    return latestAvailable;
}

export function isDesktopReleaseFeedUnavailable(error: unknown): boolean {
    const message = error instanceof Error
        ? `${error.name}: ${error.message}`
        : String(error ?? '');
    return /\b404\b|not found|could not fetch a valid release json from the remote|invalid release json/i.test(message);
}

export async function checkDesktopUpdate(force = false): Promise<Update | null> {
    if (!force && !isDesktopUpdateCheckDue()) return latestAvailable;
    if (pendingCheck) return pendingCheck;

    pendingCheck = check().then((update) => {
        latestAvailable = update;
        try {
            localStorage.setItem(LAST_CHECK_KEY, String(Date.now()));
            localStorage.removeItem(LAST_INVALID_FEED_CHECK_KEY);
            if (update) localStorage.setItem(AVAILABLE_VERSION_KEY, update.version);
            else localStorage.removeItem(AVAILABLE_VERSION_KEY);
        } catch {
            // Storage is only used to reduce repeat network checks; it is never required for updates.
        }
        return update;
    }).catch((error: unknown) => {
        if (isDesktopReleaseFeedUnavailable(error)) {
            try {
                localStorage.setItem(LAST_INVALID_FEED_CHECK_KEY, String(Date.now()));
                localStorage.removeItem(AVAILABLE_VERSION_KEY);
            } catch {
                // Missing/invalid feed checks are retried manually or after a short cooldown.
            }
            latestAvailable = null;
        }
        throw error;
    }).finally(() => {
        pendingCheck = null;
    });

    return pendingCheck;
}

export async function installDesktopUpdate(update: Update, onProgress?: Parameters<Update['downloadAndInstall']>[0]): Promise<void> {
    await update.downloadAndInstall(onProgress, { timeout: 120_000 });
    await relaunch();
}
