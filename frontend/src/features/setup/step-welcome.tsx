import { type z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useNavigate } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { errorMessage } from '@/api/errors'
import { unlockSchema } from '@/lib/validation'
import { useSetupUnlock } from '@/hooks/use-setup'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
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
import { PasswordInput } from '@/components/password-input'

type Values = z.infer<typeof unlockSchema>

export function StepWelcome() {
  const navigate = useNavigate()
  const unlock = useSetupUnlock()
  const form = useForm<Values>({
    resolver: zodResolver(unlockSchema),
    defaultValues: { secret: '' },
  })

  function onSubmit({ secret }: Values) {
    unlock.mutate(secret, {
      onSuccess: () => navigate({ to: '/installation/step-2' }),
    })
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Welcome to {APP_NAME}</CardTitle>
        <CardDescription>
          This wizard writes the server configuration, prepares the database and
          creates the first administrator. It takes a few minutes.
        </CardDescription>
      </CardHeader>
      <Form {...form}>
        <form onSubmit={form.handleSubmit(onSubmit)}>
          <CardContent className='space-y-4'>
            {unlock.isError && (
              <Alert variant='destructive'>
                <AlertDescription>
                  {errorMessage(unlock.error)}
                </AlertDescription>
              </Alert>
            )}
            <FormField
              control={form.control}
              name='secret'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Access secret</FormLabel>
                  <FormControl>
                    <PasswordInput autoComplete='off' autoFocus {...field} />
                  </FormControl>
                  <FormDescription>
                    The server printed this secret to its log when it started in
                    setup mode.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
          </CardContent>
          <CardFooter className='mt-6 justify-end'>
            <Button type='submit' disabled={unlock.isPending}>
              Continue
            </Button>
          </CardFooter>
        </form>
      </Form>
    </Card>
  )
}
