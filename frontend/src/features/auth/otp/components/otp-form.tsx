import { type z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useNavigate } from '@tanstack/react-router'
import { Loader2 } from 'lucide-react'
import { errorMessage } from '@/api/errors'
import { safeRedirect } from '@/lib/paths'
import { cn } from '@/lib/utils'
import { totpFormSchema } from '@/lib/validation'
import { useLoginTotp } from '@/hooks/use-auth'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import {
  InputOTP,
  InputOTPGroup,
  InputOTPSeparator,
  InputOTPSlot,
} from '@/components/ui/input-otp'

type OtpValues = z.infer<typeof totpFormSchema>

type OtpFormProps = React.HTMLAttributes<HTMLFormElement> & {
  redirectTo?: string
}

export function OtpForm({ className, redirectTo, ...props }: OtpFormProps) {
  const navigate = useNavigate()
  const loginTotp = useLoginTotp()

  const form = useForm<OtpValues>({
    resolver: zodResolver(totpFormSchema),
    defaultValues: { code: '' },
  })

  // eslint-disable-next-line react-hooks/incompatible-library
  const code = form.watch('code')

  function onSubmit(data: OtpValues) {
    loginTotp.mutate(data.code, {
      onSuccess: () =>
        navigate({ href: safeRedirect(redirectTo), replace: true }),
      onError: () => form.reset({ code: '' }),
    })
  }

  return (
    <Form {...form}>
      <form
        onSubmit={form.handleSubmit(onSubmit)}
        className={cn('grid gap-3', className)}
        {...props}
      >
        {loginTotp.isError && (
          <Alert variant='destructive'>
            <AlertDescription>{errorMessage(loginTotp.error)}</AlertDescription>
          </Alert>
        )}
        <FormField
          control={form.control}
          name='code'
          render={({ field }) => (
            <FormItem>
              <FormLabel className='sr-only'>Authentication code</FormLabel>
              <FormControl>
                <InputOTP
                  maxLength={6}
                  inputMode='numeric'
                  autoComplete='one-time-code'
                  autoFocus
                  {...field}
                  containerClassName='justify-between sm:[&>[data-slot="input-otp-group"]>div]:w-12'
                >
                  <InputOTPGroup>
                    <InputOTPSlot index={0} />
                    <InputOTPSlot index={1} />
                    <InputOTPSlot index={2} />
                  </InputOTPGroup>
                  <InputOTPSeparator />
                  <InputOTPGroup>
                    <InputOTPSlot index={3} />
                    <InputOTPSlot index={4} />
                    <InputOTPSlot index={5} />
                  </InputOTPGroup>
                </InputOTP>
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <Button
          className='mt-2'
          disabled={code.length < 6 || loginTotp.isPending}
        >
          {loginTotp.isPending && <Loader2 className='animate-spin' />}
          Verify
        </Button>
      </form>
    </Form>
  )
}
