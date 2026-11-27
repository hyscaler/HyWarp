import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'
import { useAuthStore } from '@/stores/auth-store'
import { useSetupStore } from '@/stores/setup-store'

afterEach(() => {
  cleanup()
  useAuthStore.getState().reset()
  useSetupStore.getState().reset()
  document.cookie.split(';').forEach((pair) => {
    const name = pair.split('=')[0].trim()
    if (name) document.cookie = `${name}=; path=/; max-age=0`
  })
})
