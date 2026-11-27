import { createFileRoute } from '@tanstack/react-router'
import { requireSetupStep } from '@/lib/guards'
import { StepWelcome } from '@/features/setup/step-welcome'

export const Route = createFileRoute('/installation/step-1')({
  beforeLoad: () => requireSetupStep(1),
  component: StepWelcome,
})
