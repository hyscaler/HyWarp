import { useEffect, useRef, useState } from 'react'
import { useForm, useWatch } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Link, useNavigate } from '@tanstack/react-router'
import { Loader2 } from 'lucide-react'
import { toast } from 'sonner'
import { errorMessage, isApiError } from '@/api/errors'
import type { ShortLink, Workspace } from '@/api/types'
import { applyFieldErrors } from '@/lib/form-errors'
import {
  clampStep,
  createInput,
  defaultsNote,
  expiryProblem,
  FIELD_LABELS,
  LAST_STEP,
  LINK_FIELDS,
  linkDefaults,
  previewBase,
  reviewRows,
  slugLockReason,
  STEP_FIELDS,
  STEP_TITLES,
  stepOfFields,
  updateInput,
  type WizardStep,
  workspaceDefaults,
  workspaceLabel,
} from '@/lib/link-wizard'
import { type LinkValues, linkSchema } from '@/lib/validation'
import {
  useCreateLink,
  useUpdateLink,
  useWorkspaceSummary,
} from '@/hooks/use-links'
import { useTags } from '@/hooks/use-tags'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
} from '@/components/ui/card'
import {
  Form,
  FormControl,
  FormDescription,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { LinkPreview } from './link-preview'
import { TagInput } from './tag-input'
import { WizardSteps } from './wizard-steps'

const STEP_HINTS: Record<WizardStep, { create: string; edit: string }> = {
  1: {
    create: 'Paste the long address. Leave the slug empty to get a short one.',
    edit: 'Where the link goes, and the slug it answers at.',
  },
  2: {
    create: 'All optional. Each can be changed later.',
    edit: 'All optional.',
  },
  3: {
    create: 'Check the link. Nothing is created until you press Create link.',
    edit: 'Check the link. Changes apply to the next visit: redirects are never cached.',
  },
}

type Props = {
  /** The workspace chosen in the sidebar: a new link is created in it, and the link edited is in it. */
  workspace: Workspace
  /** The link to edit; a new link without one. */
  link?: ShortLink
  /** The step the address asks for. */
  asked: number | undefined
  /** Moves to a step; `replace` when the address asked for one it cannot show. */
  onStep: (step: WizardStep, replace?: boolean) => void
}

/** Creates a link, or edits one, a step at a time. */
export function LinkWizard({ workspace, link, asked, onStep }: Props) {
  const navigate = useNavigate()
  const createLink = useCreateLink(workspace.id)
  const updateLink = useUpdateLink()
  const workspaceTags = useTags(workspace.id)
  // The short link base, for the preview.
  const summary = useWorkspaceSummary(workspace.id, 7)
  const defaults = workspaceDefaults(workspace, link)
  const slugLock = slugLockReason(workspace)
  const form = useForm<LinkValues>({
    resolver: zodResolver(linkSchema),
    defaultValues: linkDefaults(link, defaults),
  })
  const values = useWatch({ control: form.control }) as LinkValues
  // A link being edited passed every check when it was saved.
  const [reached, setReached] = useState<WizardStep>(link ? LAST_STEP : 1)
  const step = clampStep(asked, reached)
  /** What is wrong with the fields, for screen readers; the fields show it too. */
  const [problem, setProblem] = useState('')
  /** Why the server refused, when no field is to blame. */
  const [failure, setFailure] = useState('')
  const heading = useRef<HTMLHeadingElement>(null)
  const pending = createLink.isPending || updateLink.isPending
  const mode = link ? 'edit' : 'create'

  useEffect(() => {
    if ((asked ?? 1) !== step) onStep(step, true)
  }, [asked, step, onStep])

  useEffect(() => {
    heading.current?.focus()
  }, [step])

  /** The first message among `fields`, named by its field. */
  function describe(fields: readonly (keyof LinkValues)[]): string {
    for (const field of fields) {
      const message = form.getFieldState(field).error?.message
      if (message) return `${FIELD_LABELS[field]}: ${message}`
    }
    return ''
  }

  /** Marks an expiry that was changed to a time already past. */
  function expiryPassed(): boolean {
    const message = expiryProblem(form.getValues('expires_at'), link)
    if (message) {
      form.setError('expires_at', { type: 'validate', message })
    }
    return message !== null
  }

  function go(to: WizardStep) {
    setProblem('')
    setFailure('')
    onStep(to)
  }

  async function next() {
    const fields = STEP_FIELDS[step]
    let valid = await form.trigger(fields, { shouldFocus: true })
    if (valid && fields.includes('expires_at') && expiryPassed()) {
      form.setFocus('expires_at')
      valid = false
    }
    if (!valid) {
      setProblem(describe(fields))
      return
    }
    const to = (step + 1) as WizardStep
    setReached((before) => (to > before ? to : before))
    go(to)
  }

  /** Shows the step that asks for the first of `fields`, with its message. */
  function showFields(fields: readonly string[]) {
    const to = stepOfFields(fields) ?? step
    setFailure('')
    setProblem(describe(STEP_FIELDS[to]))
    if (to !== step) onStep(to)
  }

  function onError(error: unknown) {
    if (
      isApiError(error) &&
      applyFieldErrors(error, form.setError, LINK_FIELDS)
    ) {
      showFields(Object.keys(error.errors))
      return
    }
    setFailure(errorMessage(error))
  }

  function onSubmit(values: LinkValues) {
    if (expiryPassed()) {
      showFields(['expires_at'])
      return
    }
    setProblem('')
    setFailure('')
    if (link) {
      updateLink.mutate(
        { id: link.id, input: updateInput(link, values, slugLock !== null) },
        {
          onSuccess: () => {
            toast.success('Link saved.')
            navigate({ to: '/links', search: { workspace: workspace.id } })
          },
          onError,
        }
      )
      return
    }
    createLink.mutate(createInput(values, defaults), {
      onSuccess: (made) =>
        navigate({
          to: '/links/$id/created',
          params: { id: String(made.id) },
          replace: true,
        }),
      onError,
    })
  }

  const submit = form.handleSubmit(onSubmit, (errors) =>
    showFields(Object.keys(errors))
  )

  return (
    <Form {...form}>
      <form
        noValidate
        className='grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(18rem,24rem)] lg:items-start'
        onSubmit={(event) => {
          event.preventDefault()
          if (step === LAST_STEP) void submit(event)
          else void next()
        }}
      >
        <div className='flex min-w-0 flex-col gap-6'>
          <WizardSteps current={step} />
          <Card>
            <CardHeader>
              <h2
                ref={heading}
                tabIndex={-1}
                className='text-lg leading-none font-semibold outline-none'
              >
                {step === LAST_STEP
                  ? link
                    ? 'Review and save'
                    : 'Review and create'
                  : STEP_TITLES[step]}
              </h2>
              <CardDescription>{STEP_HINTS[step][mode]}</CardDescription>
            </CardHeader>
            <CardContent className='space-y-4'>
              {step === 1 && (
                <>
                  <div className='space-y-2'>
                    <p className='text-sm'>
                      <span className='text-muted-foreground'>Workspace: </span>
                      {workspaceLabel(workspace)}
                    </p>
                  </div>
                  <FormField
                    control={form.control}
                    name='target_url'
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{FIELD_LABELS.target_url}</FormLabel>
                        <FormControl>
                          <Input
                            type='url'
                            inputMode='url'
                            placeholder='https://example.com/a/long/page'
                            autoComplete='off'
                            {...field}
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name='slug'
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{FIELD_LABELS.slug}</FormLabel>
                        <FormControl>
                          <Input
                            placeholder={link ? undefined : 'Generated'}
                            autoComplete='off'
                            autoCapitalize='none'
                            spellCheck={false}
                            disabled={slugLock !== null}
                            {...field}
                          />
                        </FormControl>
                        <FormDescription>
                          {slugLock ??
                            'Letters, digits, dashes and underscores. Case matters.'}
                        </FormDescription>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                </>
              )}
              {step === 2 && (
                <>
                  {defaults && (
                    <p className='rounded-lg bg-muted px-3 py-2 text-sm'>
                      {defaultsNote(workspace)} Change any of them for this
                      link.
                    </p>
                  )}
                  <FormField
                    control={form.control}
                    name='title'
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{FIELD_LABELS.title}</FormLabel>
                        <FormControl>
                          <Input autoComplete='off' {...field} />
                        </FormControl>
                        <FormDescription>
                          A name for the link in this dashboard and on its
                          preview page.
                        </FormDescription>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name='tags'
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{FIELD_LABELS.tags}</FormLabel>
                        <FormControl>
                          <TagInput
                            value={field.value}
                            onChange={field.onChange}
                            suggestions={(workspaceTags.data?.items ?? []).map(
                              (tag) => tag.name
                            )}
                          />
                        </FormControl>
                        <FormDescription>
                          Labels to filter links by. A new name makes a new tag
                          for everyone in the workspace.
                        </FormDescription>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name='expires_at'
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{FIELD_LABELS.expires_at}</FormLabel>
                        <FormControl>
                          <Input type='datetime-local' {...field} />
                        </FormControl>
                        <FormDescription>
                          In your time zone. After it the link answers 410 Gone
                          and keeps its slug. Leave empty for a link that never
                          expires.
                        </FormDescription>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name='mobile_only'
                    render={({ field }) => (
                      <FormItem className='flex flex-row items-center justify-between gap-4 rounded-lg border p-3'>
                        <div className='space-y-0.5'>
                          <FormLabel>{FIELD_LABELS.mobile_only}</FormLabel>
                          <FormDescription>
                            Phones and tablets are redirected. Other devices see
                            a QR code of the short link to scan, never the
                            destination.
                          </FormDescription>
                        </div>
                        <FormControl>
                          <Switch
                            checked={field.value}
                            onCheckedChange={field.onChange}
                          />
                        </FormControl>
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name='disabled'
                    render={({ field }) => (
                      <FormItem className='flex flex-row items-center justify-between gap-4 rounded-lg border p-3'>
                        <div className='space-y-0.5'>
                          <FormLabel>{FIELD_LABELS.disabled}</FormLabel>
                          <FormDescription>
                            A disabled link answers 410 Gone until it is
                            enabled.
                          </FormDescription>
                        </div>
                        <FormControl>
                          <Switch
                            checked={field.value}
                            onCheckedChange={field.onChange}
                          />
                        </FormControl>
                      </FormItem>
                    )}
                  />
                </>
              )}
              {step === LAST_STEP && (
                <>
                  <dl className='divide-y rounded-md border text-sm'>
                    {reviewRows(
                      form.getValues(),
                      workspaceLabel(workspace)
                    ).map((row) => (
                      <div
                        key={row.label}
                        className='grid gap-1 p-3 sm:grid-cols-[8rem_1fr_auto] sm:items-baseline sm:gap-3'
                      >
                        <dt className='text-muted-foreground'>{row.label}</dt>
                        <dd className='wrap-anywhere'>{row.value}</dd>
                        <dd>
                          <Button
                            type='button'
                            variant='link'
                            className='h-auto p-0'
                            onClick={() => go(row.step)}
                          >
                            Change
                            <span className='sr-only'>
                              {' '}
                              {row.label.toLowerCase()}
                            </span>
                          </Button>
                        </dd>
                      </div>
                    ))}
                  </dl>
                  {failure && (
                    <Alert variant='destructive'>
                      <AlertTitle>
                        {link
                          ? 'The link was not saved'
                          : 'The link was not created'}
                      </AlertTitle>
                      <AlertDescription>{failure}</AlertDescription>
                    </Alert>
                  )}
                </>
              )}
              <p role='alert' className='sr-only'>
                {problem}
              </p>
            </CardContent>
            <CardFooter className='mt-6 flex-wrap justify-between gap-2'>
              {step === 1 ? (
                <Button variant='outline' asChild>
                  <Link to='/links' search={{ workspace: workspace.id }}>
                    Cancel
                  </Link>
                </Button>
              ) : (
                <Button
                  type='button'
                  variant='outline'
                  disabled={pending}
                  onClick={() => go((step - 1) as WizardStep)}
                >
                  Back
                </Button>
              )}
              <Button type='submit' disabled={pending}>
                {pending && <Loader2 className='animate-spin' />}
                {step === 1 && 'Continue to options'}
                {step === 2 && 'Continue to review'}
                {step === LAST_STEP && (link ? 'Save' : 'Create link')}
              </Button>
            </CardFooter>
          </Card>
        </div>
        <div className='lg:sticky lg:top-20'>
          <LinkPreview
            values={values}
            base={previewBase(summary.data?.link_base, link)}
            link={link}
          />
        </div>
      </form>
    </Form>
  )
}
