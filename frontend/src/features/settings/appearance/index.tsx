import { ContentSection } from '../components/content-section'
import { AppearanceForm } from './appearance-form'

export function SettingsAppearance() {
  return (
    <ContentSection
      title='Appearance'
      desc='Pick a light or dark theme, or follow your operating system.'
    >
      <AppearanceForm />
    </ContentSection>
  )
}
