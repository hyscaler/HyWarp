import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import type { Workspace } from '@/api/types'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { canManageOrganization } from '@/lib/permissions'
import { type OrganizationValues, organizationSchema } from '@/lib/validation'
import { useUpdateOrganization } from '@/hooks/use-organizations'
import { Button } from '@/components/ui/button'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'

const FIELDS = ['name', 'slug'] as const

/** The name and address; only Owners change them. */
export function DetailsForm({ organization }: { organization: Workspace }) {
  const update = useUpdateOrganization(organization.id)
  const editable = canManageOrganization(organization.role)
  const form = useForm<OrganizationValues>({
    resolver: zodResolver(organizationSchema),
    defaultValues: {
      name: organization.name,
      slug: organization.slug ?? '',
    },
  })

  function onSubmit(data: OrganizationValues) {
    update.mutate(
      { name: data.name, ...(data.slug && { slug: data.slug }) },
      {
        onSuccess: () => toast.success('Organization saved.'),
        onError: (error) => {
          if (applyFieldErrors(error, form.setError, FIELDS)) return
          handleServerError(error)
        },
      }
    )
  }

  return (
    <section className='flex flex-col gap-2'>
      <h3 className='text-lg font-semibold'>Details</h3>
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
                  <Input autoComplete='off' readOnly={!editable} {...field} />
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
                    readOnly={!editable}
                    {...field}
                  />
                </FormControl>
                <FormMessage />
              </FormItem>
            )}
          />
          {editable && (
            <Button className='w-fit' disabled={update.isPending}>
              Save
            </Button>
          )}
        </form>
      </Form>
    </section>
  )
}
