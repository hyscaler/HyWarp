import { createFileRoute } from '@tanstack/react-router'
import { SettingsTokens } from '@/features/settings/tokens'

export const Route = createFileRoute('/_authenticated/settings/tokens')({
  component: SettingsTokens,
})
