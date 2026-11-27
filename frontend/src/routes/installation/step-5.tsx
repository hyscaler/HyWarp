import { createFileRoute } from '@tanstack/react-router'
import { requireSetupStep } from '@/lib/guards'
import { StepReview } from '@/features/setup/step-review'

export const Route = createFileRoute('/installation/step-5')({
  beforeLoad: () => requireSetupStep(5),
  component: StepReview,
})
