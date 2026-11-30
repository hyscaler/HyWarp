import { Check } from 'lucide-react'
import { STEP_TITLES, WIZARD_STEPS, type WizardStep } from '@/lib/link-wizard'
import { cn } from '@/lib/utils'

/** Where the wizard is: every step by name, the current one marked. */
export function WizardSteps({ current }: { current: WizardStep }) {
  return (
    <nav aria-label='Progress'>
      <ol className='flex flex-wrap items-center gap-x-4 gap-y-2 text-sm'>
        {WIZARD_STEPS.map((step) => {
          const done = step < current
          return (
            <li
              key={step}
              aria-current={step === current ? 'step' : undefined}
              className={cn(
                'flex items-center gap-2',
                step === current ? 'font-medium' : 'text-muted-foreground'
              )}
            >
              <span
                aria-hidden='true'
                className={cn(
                  'flex size-6 items-center justify-center rounded-full border text-xs',
                  step === current && 'border-primary',
                  done && 'border-primary bg-primary text-primary-foreground'
                )}
              >
                {done ? <Check className='size-3' /> : step}
              </span>
              <span className='sr-only'>
                Step {step} of {WIZARD_STEPS.length}
                {done ? ', done' : ''}:
              </span>
              {STEP_TITLES[step]}
            </li>
          )
        })}
      </ol>
    </nav>
  )
}
