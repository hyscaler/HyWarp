import { createFileRoute, redirect } from '@tanstack/react-router'

// The list of organizations became the switcher in the sidebar; old links
// land on the settings of the chosen one.
export const Route = createFileRoute('/_authenticated/organizations/')({
  beforeLoad: () => {
    throw redirect({ to: '/organization', replace: true })
  },
})
