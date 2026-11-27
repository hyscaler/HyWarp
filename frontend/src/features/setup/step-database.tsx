import { type z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Link, useNavigate } from '@tanstack/react-router'
import { CheckCircle2, Loader2 } from 'lucide-react'
import { errorMessage } from '@/api/errors'
import { databaseServers } from '@/lib/database-servers'
import { applyFieldErrors } from '@/lib/form-errors'
import { setupDatabaseSchema, toDatabaseInput } from '@/lib/validation'
import { useSetupDatabase } from '@/hooks/use-setup'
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
import { Input } from '@/components/ui/input'
import { RadioGroup, RadioGroupItem } from '@/components/ui/radio-group'

type Values = z.infer<typeof setupDatabaseSchema>

const DESCRIPTION =
  'A database server for production, or a SQLite file for small installs.'

export function StepDatabase() {
  const navigate = useNavigate()
  const database = useSetupDatabase()
  const form = useForm<Values>({
    resolver: zodResolver(setupDatabaseSchema),
    defaultValues: {
      kind: 'sqlite',
      url: '',
      path: 'data/hywarp.db',
    },
  })
  // eslint-disable-next-line react-hooks/incompatible-library
  const kind = form.watch('kind')
  const server = databaseServers.find((s) => s.kind === kind)

  function onSubmit(values: Values) {
    database.mutate(toDatabaseInput(values), {
      onError: (error) => {
        applyFieldErrors(error, form.setError, ['path', 'kind', 'url'])
      },
    })
  }

  // A tested connection is stale once the inputs change.
  function resetTest() {
    if (!database.isIdle) database.reset()
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Database</CardTitle>
        <CardDescription>
          {DESCRIPTION} The connection is tested before you continue.
        </CardDescription>
      </CardHeader>
      <Form {...form}>
        <form onSubmit={form.handleSubmit(onSubmit)} onChange={resetTest}>
          <CardContent className='space-y-4'>
            <FormField
              control={form.control}
              name='kind'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Database</FormLabel>
                  <FormControl>
                    <RadioGroup
                      value={field.value}
                      onValueChange={(value) => {
                        field.onChange(value)
                        resetTest()
                      }}
                      className='flex flex-wrap gap-6'
                    >
                      {[
                        { kind: 'sqlite', label: 'SQLite' },
                        ...databaseServers,
                      ].map((choice) => (
                        <FormItem
                          key={choice.kind}
                          className='flex items-center gap-2'
                        >
                          <FormControl>
                            <RadioGroupItem value={choice.kind} />
                          </FormControl>
                          <FormLabel className='font-normal'>
                            {choice.label}
                          </FormLabel>
                        </FormItem>
                      ))}
                    </RadioGroup>
                  </FormControl>
                </FormItem>
              )}
            />
            {server && (
              <FormField
                control={form.control}
                name='url'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>Connection URL</FormLabel>
                    <FormControl>
                      <Input
                        autoComplete='off'
                        placeholder={server.placeholder}
                        className='font-mono'
                        {...field}
                      />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
            )}
            {kind === 'sqlite' && (
              <FormField
                control={form.control}
                name='path'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>File path</FormLabel>
                    <FormControl>
                      <Input className='font-mono' {...field} />
                    </FormControl>
                    <FormDescription>
                      Relative paths start at the installation folder.
                    </FormDescription>
                    <FormMessage />
                  </FormItem>
                )}
              />
            )}
            {database.isSuccess && (
              <Alert>
                <CheckCircle2 />
                <AlertDescription>
                  Connected. You can continue.
                </AlertDescription>
              </Alert>
            )}
            {database.isError && (
              <Alert variant='destructive'>
                <AlertDescription>
                  {errorMessage(database.error)}
                </AlertDescription>
              </Alert>
            )}
          </CardContent>
          <CardFooter className='mt-6 justify-between gap-2'>
            <Button variant='outline' asChild>
              <Link to='/installation/step-2'>Back</Link>
            </Button>
            <div className='flex gap-2'>
              <Button
                type='submit'
                variant='outline'
                disabled={database.isPending}
              >
                {database.isPending && <Loader2 className='animate-spin' />}
                Test connection
              </Button>
              <Button
                type='button'
                disabled={!database.isSuccess}
                onClick={() => navigate({ to: '/installation/step-4' })}
              >
                Continue
              </Button>
            </div>
          </CardFooter>
        </form>
      </Form>
    </Card>
  )
}
