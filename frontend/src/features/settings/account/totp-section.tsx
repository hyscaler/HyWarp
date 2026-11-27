import { useState } from 'react'
import { type z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import type { TotpSetup } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { totpDisableSchema, totpFormSchema } from '@/lib/validation'
import { useTotpDisable, useTotpEnable, useTotpSetup } from '@/hooks/use-me'
import { useCurrentUser } from '@/hooks/use-session'
import { Badge } from '@/components/ui/badge'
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
import { PasswordInput } from '@/components/password-input'

export function TotpSection() {
  const user = useCurrentUser()
  const enabled = user?.totp_enabled ?? false

  return (
    <div className='space-y-4'>
      <div className='flex items-center gap-2'>
        <h4 className='font-medium'>Two-factor authentication</h4>
        <Badge variant={enabled ? 'default' : 'secondary'}>
          {enabled ? 'On' : 'Off'}
        </Badge>
      </div>
      {enabled ? <DisableTotp /> : <EnableTotp />}
    </div>
  )
}

function EnableTotp() {
  const [setup, setSetup] = useState<TotpSetup | null>(null)
  const totpSetup = useTotpSetup()

  if (!setup) {
    return (
      <div className='space-y-3'>
        <p className='text-sm text-muted-foreground'>
          Ask for a 6-digit code from an authenticator app at every sign-in.
        </p>
        <Button
          type='button'
          disabled={totpSetup.isPending}
          onClick={() =>
            totpSetup.mutate(undefined, {
              onSuccess: setSetup,
              onError: handleServerError,
            })
          }
        >
          Set up two-factor authentication
        </Button>
      </div>
    )
  }

  return <ConfirmTotp setup={setup} onCancel={() => setSetup(null)} />
}

function ConfirmTotp({
  setup,
  onCancel,
}: {
  setup: TotpSetup
  onCancel: () => void
}) {
  const totpEnable = useTotpEnable()
  const form = useForm<z.infer<typeof totpFormSchema>>({
    resolver: zodResolver(totpFormSchema),
    defaultValues: { code: '' },
  })

  function onSubmit({ code }: z.infer<typeof totpFormSchema>) {
    totpEnable.mutate(code, {
      onSuccess: () => toast.success('Two-factor authentication is on.'),
      onError: (error) => {
        if (hasStatus(error, 422)) {
          form.setError('code', {
            type: 'server',
            message: 'That code is not correct. Try the next one.',
          })
          return
        }
        handleServerError(error)
      },
    })
  }

  return (
    <Form {...form}>
      <form onSubmit={form.handleSubmit(onSubmit)} className='space-y-4'>
        <p className='text-sm text-muted-foreground'>
          Add this account to your authenticator app with the setup link or the
          secret key, then enter the code it shows.
        </p>
        <FormItem>
          <FormLabel>Setup link</FormLabel>
          <Input readOnly value={setup.otpauth_url} className='font-mono' />
        </FormItem>
        <FormItem>
          <FormLabel>Secret key</FormLabel>
          <Input readOnly value={setup.secret} className='font-mono' />
        </FormItem>
        <FormField
          control={form.control}
          name='code'
          render={({ field }) => (
            <FormItem>
              <FormLabel>Code</FormLabel>
              <FormControl>
                <Input
                  inputMode='numeric'
                  autoComplete='one-time-code'
                  maxLength={6}
                  className='w-32'
                  {...field}
                />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <div className='flex gap-2'>
          <Button type='submit' disabled={totpEnable.isPending}>
            Turn on
          </Button>
          <Button type='button' variant='outline' onClick={onCancel}>
            Cancel
          </Button>
        </div>
      </form>
    </Form>
  )
}

function DisableTotp() {
  const totpDisable = useTotpDisable()
  const form = useForm<z.infer<typeof totpDisableSchema>>({
    resolver: zodResolver(totpDisableSchema),
    defaultValues: { password: '' },
  })

  function onSubmit({ password }: z.infer<typeof totpDisableSchema>) {
    totpDisable.mutate(password, {
      onSuccess: () => toast.success('Two-factor authentication is off.'),
      onError: (error) => {
        if (hasStatus(error, 422)) {
          form.setError('password', {
            type: 'server',
            message: 'The password is not correct.',
          })
          return
        }
        handleServerError(error)
      },
    })
  }

  return (
    <Form {...form}>
      <form onSubmit={form.handleSubmit(onSubmit)} className='space-y-4'>
        <FormField
          control={form.control}
          name='password'
          render={({ field }) => (
            <FormItem>
              <FormLabel>Password</FormLabel>
              <FormControl>
                <PasswordInput autoComplete='current-password' {...field} />
              </FormControl>
              <FormDescription>
                Confirm with your password to turn two-factor authentication
                off.
              </FormDescription>
              <FormMessage />
            </FormItem>
          )}
        />
        <Button
          type='submit'
          variant='destructive'
          disabled={totpDisable.isPending}
        >
          Turn off
        </Button>
      </form>
    </Form>
  )
}
