import { useEffect, useState } from 'react'

/** How often the time "now" moves on, in milliseconds. */
export const NOW_TICK_MS = 60_000

/** The time now in Unix seconds, moving on every minute, for "3 minutes ago". */
export function useNow(tick = NOW_TICK_MS): number {
  const [now, setNow] = useState(() => Date.now() / 1000)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now() / 1000), tick)
    return () => clearInterval(timer)
  }, [tick])
  return now
}
