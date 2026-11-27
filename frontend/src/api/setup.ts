import { api } from './client'
import type {
  SetupAdminInput,
  SetupDatabaseInput,
  SetupInstallResult,
  SetupReview,
  SetupServerInput,
  SetupStatus,
  SetupUnlockResult,
} from './types'

export const setupApi = {
  status: (signal?: AbortSignal) =>
    api.get<SetupStatus>('/setup/status', signal),
  unlock: (secret: string) =>
    api.post<SetupUnlockResult>('/setup/unlock', { secret }),
  server: (input: SetupServerInput) => api.post<void>('/setup/server', input),
  database: (input: SetupDatabaseInput) =>
    api.post<void>('/setup/database', input),
  admin: (input: SetupAdminInput) => api.post<void>('/setup/admin', input),
  review: (signal?: AbortSignal) =>
    api.get<SetupReview>('/setup/review', signal),
  install: () => api.post<SetupInstallResult>('/setup/install', {}),
}
