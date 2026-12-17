// Fails the production build if Angular emits inline scripts, because the
// preprod/production Nginx CSP uses `script-src 'self'` without inline-script
// exceptions. Angular's critical-CSS inliner inserts an inline script that
// switches the external stylesheet from media="print" to media="all"; if CSP
// blocks it, the app loads unstyled.
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const indexPath = fileURLToPath(new URL('../dist/web/browser/index.html', import.meta.url));
const html = await readFile(indexPath, 'utf8');
const inlineScripts = [...html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)]
  .filter(([, attrs]) => !/\bsrc\s*=/i.test(attrs))
  .map(([, , body]) => body.trim());

if (inlineScripts.length > 0) {
  console.error(
    'Production index.html contains inline <script> blocks, which the Nginx CSP ' +
      "(`script-src 'self'`) will block. Keep optimization.styles.inlineCritical disabled " +
      'in angular.json (or update the CSP with the matching hash).',
  );
  process.exit(1);
}

if (!/<link\b[^>]*rel="stylesheet"[^>]*>/i.test(html)) {
  console.error('Production index.html has no external stylesheet link.');
  process.exit(1);
}

console.log('CSP build check passed: no inline scripts in production index.html.');
