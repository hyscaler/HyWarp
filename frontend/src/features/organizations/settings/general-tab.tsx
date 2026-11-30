import { useRef, useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import { errorMessage, isApiError } from '@/api/errors'
import { LOGO_MAX_BYTES, LOGO_TYPES } from '@/api/organizations'
import type { Workspace } from '@/api/types'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { canEditProfile, canManageOrganization } from '@/lib/permissions'
import {
  type OrganizationSettingsValues,
  organizationSettingsSchema,
} from '@/lib/validation'
import {
  useRemoveLogo,
  useSetLogo,
  useUpdateOrganization,
} from '@/hooks/use-organizations'
import { Button } from '@/components/ui/button'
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
import { ConfirmDialog } from '@/components/confirm-dialog'
import { WorkspaceAvatar } from '@/components/workspace-avatar'

const FIELDS = ['name', 'slug', 'description'] as const
const BAD_LOGO = 'Use a PNG, JPEG or WebP image of at most 256 KiB.'

/** The logo: admins and owners upload a small image or remove it. */
function LogoField({ organization }: { organization: Workspace }) {
  const setLogo = useSetLogo(organization.id)
  const removeLogo = useRemoveLogo(organization.id)
  const input = useRef<HTMLInputElement>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [removing, setRemoving] = useState(false)
  const editable = canEditProfile(organization.role)

  function upload(file: File | undefined) {
    if (!file) return
    setProblem(null)
    // The server decides by the file's bytes; this only saves a round trip.
    const known = (LOGO_TYPES as readonly string[]).includes(file.type)
    if (!known || file.size > LOGO_MAX_BYTES) {
      setProblem(BAD_LOGO)
      return
    }
    setLogo.mutate(file, {
      onSuccess: () => toast.success('Logo saved.'),
      onError: (error) =>
        isApiError(error) && (error.status === 422 || error.status === 413)
          ? setProblem(BAD_LOGO)
          : setProblem(errorMessage(error)),
    })
  }

  return (
    <section className='flex flex-col gap-2' aria-labelledby='logo-heading'>
      <h2 id='logo-heading' className='text-lg font-semibold'>
        Logo
      </h2>
      <div className='flex flex-wrap items-center gap-4'>
        <WorkspaceAvatar workspace={organization} className='size-16 text-xl' />
        {editable ? (
          <div className='flex flex-wrap gap-2'>
            <input
              ref={input}
              type='file'
              accept={LOGO_TYPES.join(',')}
              className='sr-only'
              tabIndex={-1}
              aria-hidden='true'
              onChange={(event) => {
                upload(event.target.files?.[0])
                event.target.value = ''
              }}
            />
            <Button
              type='button'
              variant='outline'
              disabled={setLogo.isPending}
              onClick={() => input.current?.click()}
            >
              {organization.logo ? 'Replace logo' : 'Upload logo'}
            </Button>
            {organization.logo && (
              <Button
                type='button'
                variant='outline'
                onClick={() => setRemoving(true)}
              >
                Remove logo
              </Button>
            )}
          </div>
        ) : (
          <p className='text-sm text-muted-foreground'>
            Admins and owners change the logo.
          </p>
        )}
      </div>
      {editable && (
        <p className='text-sm text-muted-foreground'>
          PNG, JPEG or WebP, up to 256 KiB. Square images fit best. Members see
          it in the sidebar.
        </p>
      )}
      {problem && (
        <p role='alert' className='text-sm text-destructive'>
          {problem}
        </p>
      )}
      {removing && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && setRemoving(false)}
          title='Remove logo'
          desc={`Remove the logo of ${organization.name}? Members see its initials instead.`}
          confirmText='Remove logo'
          destructive
          isLoading={removeLogo.isPending}
          handleConfirm={() =>
            removeLogo.mutate(undefined, {
              onSuccess: () => {
                toast.success('Logo removed.')
                setRemoving(false)
              },
              onError: handleServerError,
            })
          }
        />
      )}
    </section>
  )
}

/** Name, address, description and logo. Owners change the name and address; admins the rest. */
export function GeneralTab({ organization }: { organization: Workspace }) {
  const update = useUpdateOrganization(organization.id)
  const owner = canManageOrganization(organization.role)
  const editor = canEditProfile(organization.role)
  const form = useForm<OrganizationSettingsValues>({
    resolver: zodResolver(organizationSettingsSchema),
    defaultValues: {
      name: organization.name,
      slug: organization.slug ?? '',
      description: organization.description,
    },
  })

  function onSubmit(data: OrganizationSettingsValues) {
    const input = owner
      ? {
          name: data.name,
          ...(data.slug && { slug: data.slug }),
          description: data.description,
        }
      : { description: data.description }
    update.mutate(input, {
      onSuccess: () => toast.success('Organization saved.'),
      onError: (error) => {
        if (applyFieldErrors(error, form.setError, FIELDS)) return
        handleServerError(error)
      },
    })
  }

  return (
    <div className='flex flex-col gap-8'>
      <section
        className='flex flex-col gap-2'
        aria-labelledby='details-heading'
      >
        <h2 id='details-heading' className='text-lg font-semibold'>
          Details
        </h2>
        <Form {...form}>
          <form
            onSubmit={form.handleSubmit(onSubmit)}
            className='grid max-w-md gap-4'
          >
            <FormField
              control={form.control}
              name='name'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Name</FormLabel>
                  <FormControl>
                    <Input autoComplete='off' readOnly={!owner} {...field} />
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
                  <FormLabel>Address</FormLabel>
                  <FormControl>
                    <Input
                      autoComplete='off'
                      spellCheck={false}
                      readOnly={!owner}
                      {...field}
                    />
                  </FormControl>
                  <FormDescription>
                    {owner
                      ? '3 to 40 lower-case letters, digits or dashes. Changing it frees the old address for others.'
                      : 'Only owners change the name and the address.'}
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='description'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Description</FormLabel>
                  <FormControl>
                    <Input autoComplete='off' readOnly={!editor} {...field} />
                  </FormControl>
                  <FormDescription>
                    One line about the organization, up to 280 characters.
                    Members see it on this page.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
            {editor && (
              <Button className='w-fit' disabled={update.isPending}>
                Save details
              </Button>
            )}
          </form>
        </Form>
      </section>
      <LogoField organization={organization} />
    </div>
  )
}
