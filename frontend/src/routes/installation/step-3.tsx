import { createFileRoute } from '@tanstack/react-router'
import { requireSetupStep } from '@/lib/guards'
import { StepDatabase } from '@/features/setup/step-database'

export const Route = createFileRoute('/installation/step-3')({
  beforeLoad: () => requireSetupStep(3),
  component: StepDatabase,
})
