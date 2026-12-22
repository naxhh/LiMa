// `web-ext lint` on the Firefox build (build it first: `pnpm lint:firefox` does).
//
// web-ext cannot ignore a single warning, so this runs it with JSON output and fails on any error
// and on any warning that is not in the allow-list below. Add to the list only with a reason.
import { spawnSync } from 'node:child_process';

const SOURCE = '.output/firefox-mv3';

/** Known harmless warnings: matched by code and by file. */
const ALLOWED = [
  {
    code: 'UNSAFE_VAR_ASSIGNMENT',
    file: /^content-scripts\/content\.js$/,
    why: "The in-page button sets `innerHTML` to a template made only of the constant CSS string: no page or user data goes into it (the label is set with textContent).",
  },
  {
    code: 'UNSAFE_VAR_ASSIGNMENT',
    file: /^chunks\/jsx-runtime-.*\.js$/,
    why: "React DOM's own `innerHTML` use, inside the library. This code base never uses `dangerouslySetInnerHTML`.",
  },
];

const run = spawnSync('pnpm', ['exec', 'web-ext', 'lint', '--source-dir', SOURCE, '--output', 'json'], { encoding: 'utf8' });
if (run.error) throw run.error;

let report;
try {
  report = JSON.parse(run.stdout);
} catch {
  console.error(run.stdout, run.stderr);
  console.error('web-ext lint did not print a JSON report.');
  process.exit(1);
}

const allowed = (w) => ALLOWED.some((a) => a.code === w.code && a.file.test(w.file ?? ''));
const loud = (w) => `${w.code} ${w.file ?? ''}:${w.line ?? '?'} ${w.message}`;
const warnings = report.warnings.filter((w) => !allowed(w));

for (const e of report.errors) console.error(`error   ${loud(e)}`);
for (const w of warnings) console.error(`warning ${loud(w)}`);
console.log(
  `web-ext lint: ${report.errors.length} errors, ${warnings.length} warnings (${report.warnings.length - warnings.length} allow-listed), ${report.notices.length} notices`,
);
process.exit(report.errors.length || warnings.length ? 1 : 0);
