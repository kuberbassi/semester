import axios, { AxiosError, type AxiosAdapter, type AxiosInstance } from 'axios';

/**
 * Compatibility boundary for retired browser REST call sites.
 * The supported app uses its local SQLite bridge; no remote API is configured.
 */
const rejectRemoteRequest: AxiosAdapter = (config) => Promise.reject(
    new AxiosError(
        'Remote server access is not available in the local-first app.',
        AxiosError.ERR_NOT_SUPPORT,
        config,
    ),
);

const api: AxiosInstance = axios.create({ adapter: rejectRemoteRequest });

export default api;
