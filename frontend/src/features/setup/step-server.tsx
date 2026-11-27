import { type z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Link, useNavigate } from '@tanstack/react-router'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { type SetupServerValues, setupServerSchema } from '@/lib/validation'
import { useSetupServer } from '@/hooks/use-setup'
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
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'

const FIELDS = ['public_url', 'bind_host', 'port', 'behind_proxy'] as const

export function StepServer() {
  const navigate = useNavigate()
  const server = useSetupServer()
  const form = useForm<
    SetupServerValues,
    unknown,
    z.output<typeof setupServerSchema>
  >({
    resolver: zodResolver(setupServerSchema),
    defaultValues: {
      public_url: window.location.origin,
      bind_host: '127.0.0.1',
      port: 8080,
      behind_proxy: true,
    },
  })

  function onSubmit(data: z.output<typeof setupServerSchema>) {
    server.mutate(data, {
      onSuccess: () => navigate({ to: '/installation/step-3' }),
      onError: (error) => {
        if (!applyFieldErrors(error, form.setError, FIELDS)) {
          handleServerError(error)
        }
      },
    })
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Server</CardTitle>
        <CardDescription>
          Where people reach the app and where the server listens.
        </CardDescription>
      </CardHeader>
      <Form {...form}>
        <form onSubmit={form.handleSubmit(onSubmit)}>
          <CardContent className='space-y-4'>
            <FormField
              control={form.control}
              name='public_url'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Public URL</FormLabel>
                  <FormControl>
                    <Input placeholder='https://app.example.com' {...field} />
                  </FormControl>
                  <FormDescription>
                    The address people type in the browser. With https the
                    session cookie is marked Secure.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
            <div className='grid gap-4 sm:grid-cols-[1fr_8rem]'>
              <FormField
                control={form.control}
                name='bind_host'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>Bind address</FormLabel>
                    <FormControl>
                      <Input {...field} />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
              <FormField
                control={form.control}
                name='port'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>Port</FormLabel>
                    <FormControl>
                      <Input
                        type='number'
                        inputMode='numeric'
                        min={1}
                        max={65535}
                        {...field}
                        value={String(field.value ?? '')}
                      />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
            </div>
            <FormField
              control={form.control}
              name='behind_proxy'
              render={({ field }) => (
                <FormItem className='flex flex-row items-center justify-between rounded-lg border p-3'>
                  <div className='space-y-0.5'>
                    <FormLabel>Behind a reverse proxy</FormLabel>
                    <FormDescription>
                      Trust the forwarded client address from a proxy such as
                      nginx or Caddy.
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
          </CardContent>
          <CardFooter className='mt-6 justify-between'>
            <Button variant='outline' asChild>
              <Link to='/installation/step-1'>Back</Link>
            </Button>
            <Button type='submit' disabled={server.isPending}>
              Continue
            </Button>
          </CardFooter>
        </form>
      </Form>
    </Card>
  )
}
