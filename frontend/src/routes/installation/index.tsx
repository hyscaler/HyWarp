import { createFileRoute, redirect } from '@tanstack/react-router'

export const Route = createFileRoute('/installation/')({
  beforeLoad: () => {
    throw redirect({ to: '/installation/step-1', replace: true })
  },
})
