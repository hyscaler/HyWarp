import type { SetupStep } from '@/stores/setup-store'

export const STEP_TITLES: Record<SetupStep, string> = {
  1: 'Welcome',
  2: 'Server',
  3: 'Database',
  4: 'Administrator',
  5: 'Install',
}
