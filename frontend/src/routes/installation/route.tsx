import { createFileRoute } from '@tanstack/react-router'
import { SetupLayout } from '@/features/setup/setup-layout'

export const Route = createFileRoute('/installation')({
  component: SetupLayout,
})
