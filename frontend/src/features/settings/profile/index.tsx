import { ContentSection } from '../components/content-section'
import { ProfileForm } from './profile-form'

export function SettingsProfile() {
  return (
    <ContentSection title='Profile' desc='How your name appears in the app.'>
      <ProfileForm />
    </ContentSection>
  )
}
