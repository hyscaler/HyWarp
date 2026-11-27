import type { DatabaseServerKind } from '@/api/types'

/** The database servers the setup wizard offers, beside a SQLite file. */
export const databaseServers: {
  kind: DatabaseServerKind
  label: string
  start: string
  pattern: RegExp
  placeholder: string
}[] = [
  {
    kind: 'postgres',
    label: 'PostgreSQL',
    start: 'postgres:// or postgresql://',
    pattern: /^postgres(ql)?:\/\/.+/,
    placeholder: 'postgres://user:password@localhost:5432/hywarp',
  },
]
