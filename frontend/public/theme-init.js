// Applies the saved theme before the app renders, so a dark theme does not
// flash white. Loaded as a file because the CSP forbids inline scripts.
// The cookie name matches THEME_COOKIE_NAME in src/context/theme-provider.tsx.
;(function () {
  var match = document.cookie.match(/(?:^|; )hywarp_theme=([^;]*)/)
  var theme = match ? match[1] : 'system'
  if (theme !== 'light' && theme !== 'dark') {
    theme = window.matchMedia('(prefers-color-scheme: dark)').matches
      ? 'dark'
      : 'light'
  }
  document.documentElement.classList.add(theme)
})()
