import { describe, expect, it } from 'vitest'
import {
  HOME_PATH,
  isInstallationPath,
  isPublicPath,
  safeRedirect,
  setupStepPath,
} from './paths'

describe('isInstallationPath', () => {
  it('matches the wizard and nothing else', () => {
    expect(isInstallationPath('/installation')).toBe(true)
    expect(isInstallationPath('/installation/step-3')).toBe(true)
    expect(isInstallationPath('/installations')).toBe(false)
    expect(isInstallationPath('/')).toBe(false)
  })
})

describe('isPublicPath', () => {
  it('knows the pages that need no session', () => {
    for (const path of [
      '/',
      '/sign-in',
      '/otp',
      '/invite',
      '/401',
      '/403',
      '/404',
      '/500',
      '/503',
    ]) {
      expect(isPublicPath(path)).toBe(true)
    }
    expect(isPublicPath('/installation/step-1')).toBe(true)
    expect(isPublicPath('/dashboard')).toBe(false)
    expect(isPublicPath('/users')).toBe(false)
  })
})

describe('setupStepPath', () => {
  it('builds the step URL', () => {
    expect(setupStepPath(4)).toBe('/installation/step-4')
  })
})

describe('safeRedirect', () => {
  it('keeps local paths with search and hash', () => {
    expect(safeRedirect('/users?page=2#top')).toBe('/users?page=2#top')
    expect(safeRedirect('/')).toBe('/')
  })

  it('rejects anything that could leave the origin', () => {
    expect(safeRedirect(undefined)).toBe(HOME_PATH)
    expect(safeRedirect(42)).toBe(HOME_PATH)
    expect(safeRedirect('')).toBe(HOME_PATH)
    expect(safeRedirect('https://evil.example')).toBe(HOME_PATH)
    expect(safeRedirect('//evil.example')).toBe(HOME_PATH)
    expect(safeRedirect('/\\evil.example')).toBe(HOME_PATH)
    expect(safeRedirect('javascript:alert(1)', '/home')).toBe('/home')
  })

  it('does not loop back into sign-in or the wizard', () => {
    expect(safeRedirect('/sign-in?redirect=/x')).toBe(HOME_PATH)
    expect(safeRedirect('/otp')).toBe(HOME_PATH)
    expect(safeRedirect('/installation/step-2')).toBe(HOME_PATH)
  })
})
