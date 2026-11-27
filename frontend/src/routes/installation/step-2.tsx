import { createFileRoute } from '@tanstack/react-router'
import { requireSetupStep } from '@/lib/guards'
import { StepServer } from '@/features/setup/step-server'

export const Route = createFileRoute('/installation/step-2')({
  beforeLoad: () => requireSetupStep(2),
  component: StepServer,
})
