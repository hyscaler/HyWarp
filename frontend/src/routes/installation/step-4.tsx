import { createFileRoute } from '@tanstack/react-router'
import { requireSetupStep } from '@/lib/guards'
import { StepAdmin } from '@/features/setup/step-admin'

export const Route = createFileRoute('/installation/step-4')({
  beforeLoad: () => requireSetupStep(4),
  component: StepAdmin,
})
