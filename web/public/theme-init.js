// Applies the stored theme/accent before Angular boots to avoid a flash.
// Served as an external script so the production CSP can use script-src 'self'.
try {
  const theme = localStorage.getItem('kernote.theme') ?? localStorage.getItem('kerno.theme');
  if (theme === 'light' || theme === 'dark') {
    document.documentElement.dataset.theme = theme;
  }
  const accent = localStorage.getItem('kernote.accent') ?? localStorage.getItem('kerno.accent');
  if (accent === 'blue' || accent === 'violet' || accent === 'rose' || accent === 'amber') {
    document.documentElement.dataset.accent = accent;
  }
} catch (_) {
  // Private mode or unavailable storage: keep the system/emerald defaults.
}
