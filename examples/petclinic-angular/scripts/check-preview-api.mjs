// Checks that the preview API answers every route it declares.
//
// `check-endpoint-parity.mjs` proves that the stub's table and
// `linda_core::endpoints::ACTUATOR_ENDPOINTS` say the same thing. This script
// proves the table is not a promise the stub forgets to keep: it boots the stub on
// an ephemeral port and requests every route the table declares, with a concrete
// name for each parameter. A route published in the index and mentioned in a
// description but with no handler behind it is exactly the failure the comparison
// cannot see, because the table is what it compares.
//
// Usage:
//
//     npm run check:stub
//
// The stub is spawned as a child process, so this runs anywhere Node runs, with or
// without the Rust backend and without touching the developer's own preview on
// 8080 — `PREVIEW_API_PORT=0` asks the system for a free port and the stub reports
// the one it got.
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const stubPath = fileURLToPath(new URL('./preview-api.mjs', import.meta.url));

/**
 * Every `{ path, methods }` of the stub's endpoint table, in file order, one entry
 * per method: the table spells the methods of a route as one string, and a route
 * is checked once per method it claims to answer.
 */
function declaredRoutes(source) {
  const table = source.slice(
    source.indexOf('const actuatorEndpoints = ['),
    source.indexOf('/** The index document'),
  );
  const routes = [];
  for (const match of table.matchAll(/\{\s*path:\s*'([^']+)',\s*methods:\s*'([^']+)'\s*\}/g)) {
    const [, path, methods] = match;
    for (const method of methods.split(',').map((method) => method.trim())) {
      routes.push({ path, method });
    }
  }
  return routes;
}

const routes = declaredRoutes(readFileSync(stubPath, 'utf8'));
if (routes.length === 0) {
  console.error('the stub declares no routes; the table was renamed or moved');
  process.exit(1);
}

/**
 * Where a path parameter of a route is sampled from.
 *
 * The value comes from the list the backend publishes — the first metric, the first
 * job, the first cache, the first logger — instead of being invented here, so the
 * check keeps working when the example renames its jobs. A route whose parameters
 * are not covered is reported instead of guessed: the table gained a parameter and
 * this list has to say where its value comes from.
 */
const SAMPLE_SOURCES = [
  {
    route: /^\/metrics\/:name$/,
    from: async (get) => (await get('/actuator/metrics')).names[0],
  },
  {
    route: /^\/jobs\/:name(\/run|\/pause|\/resume)?$/,
    from: async (get) => (await get('/actuator/jobs')).jobs[0]?.name,
  },
  {
    route: /^\/caches\/:name$/,
    from: async (get) => (await get('/actuator/caches')).caches[0]?.name,
  },
  {
    route: /^\/loggers\/:name$/,
    from: async (get) => Object.keys((await get('/actuator/loggers')).loggers ?? {})[0],
  },
  {
    route: /:id/,
    from: async (get) => String((await get('/api/v1/pets')).pets[0]?.id ?? ''),
  },
];

/** The paths in the table are relative to `/actuator`, like the index says. */
const BASE = '/actuator';

const child = spawn(process.execPath, [stubPath], {
  env: { ...process.env, PREVIEW_API_PORT: '0', PREVIEW_API_HOST: '127.0.0.1' },
  stdio: ['ignore', 'pipe', 'inherit'],
});

/** The listening line, so the requests go to the port the stub actually bound. */
function listeningPort() {
  return new Promise((resolve, reject) => {
    let buffered = '';
    const timer = setTimeout(
      () => reject(new Error(`the stub did not report a port: ${buffered.trim()}`)),
      10_000,
    );
    child.stdout.on('data', (chunk) => {
      buffered += chunk;
      const match = buffered.match(/listening on http:\/\/[^:]+:(\d+)/);
      if (match) {
        clearTimeout(timer);
        resolve(Number(match[1]));
      }
    });
    child.once('exit', (code) =>
      reject(new Error(`the stub exited with ${code} before listening`)),
    );
  });
}

const port = await listeningPort();
const base = `http://127.0.0.1:${port}`;

async function request(method, path, body) {
  const response = await fetch(`${base}${path}`, {
    method,
    headers: {
      accept: 'application/json, text/plain, */*',
      ...(body === undefined ? {} : { 'content-type': 'application/json' }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  let parsed;
  try {
    parsed = JSON.parse(text);
  } catch {
    parsed = undefined;
  }
  return { status: response.status, text, body: parsed };
}

async function get(path) {
  const answer = await request('GET', path);
  if (answer.status >= 400) {
    throw new Error(`GET ${path} answered ${answer.status}: ${answer.text.slice(0, 120)}`);
  }
  return answer.body;
}

const failures = [];
let answered = 0;

for (const { path, method } of routes) {
  let concrete = path;
  for (const { route, from } of SAMPLE_SOURCES) {
    if (!route.test(path) || !concrete.includes(':')) {
      continue;
    }
    const parameter = concrete.slice(concrete.indexOf(':')).split('/')[0];
    let value;
    try {
      value = await from(get);
    } catch (error) {
      failures.push(`${method} ${path}: could not sample ${parameter} (${error.message})`);
      continue;
    }
    if (!value) {
      failures.push(`${method} ${path}: nothing to sample ${parameter} from`);
      continue;
    }
    concrete = concrete.replace(parameter, encodeURIComponent(value));
  }
  if (concrete.includes(':')) {
    failures.push(`${method} ${path}: no sample is defined for its parameters`);
    continue;
  }

  const answer = await request(method, `${BASE}${concrete}`, method === 'POST' ? {} : undefined);
  if (answer.text.includes('is not mapped')) {
    failures.push(`${method} ${path}: declared but not answered (${method} ${BASE}${concrete})`);
    continue;
  }
  if (answer.status >= 400) {
    failures.push(`${method} ${path} answered ${answer.status}: ${answer.text.slice(0, 120)}`);
    continue;
  }
  answered += 1;
}

// The guarantee the Rust endpoint makes with a test of its own, so the stub is held
// to the same contract and not merely to «some response»: reading a job answers the
// row the listing publishes, field for field.
const listed = await get('/actuator/jobs');
for (const row of listed.jobs) {
  const read = await request('GET', `/actuator/jobs/${encodeURIComponent(row.name)}`);
  if (read.status !== 200) {
    failures.push(`GET /actuator/jobs/{name} answered ${read.status} for ${row.name}`);
    continue;
  }
  const listedKeys = Object.keys(row).sort().join(',');
  const readKeys = Object.keys(read.body ?? {})
    .sort()
    .join(',');
  if (listedKeys !== readKeys) {
    failures.push(
      `GET /actuator/jobs/{name} publishes different fields for ${row.name}: ` +
        `${readKeys} instead of ${listedKeys}`,
    );
  }
}
// A parked job is the one row whose counters cannot move between the two reads —
// its cadence is stopped — so the comparison is exact instead of approximate.
const parked = listed.jobs.find((job) => job.state === 'paused') ?? listed.jobs[0];
const detail = await request('GET', `/actuator/jobs/${encodeURIComponent(parked.name)}`);
if (JSON.stringify(detail.body) !== JSON.stringify(parked)) {
  failures.push(`GET /actuator/jobs/${parked.name} disagrees with the row the listing publishes`);
}
// The aggregate names the probes it serves, and every name in that list is a chip
// the dashboard draws: a group announced with no route behind it would show up as
// `UNKNOWN` in the footer, which is the same as a lie told politely.
const aggregate = await get('/actuator/health');
const announcedGroups = Array.isArray(aggregate.groups) ? aggregate.groups : [];
if (announcedGroups.length === 0) {
  failures.push('GET /actuator/health announces no health group to probe');
}
for (const group of announcedGroups) {
  const probe = await request('GET', `/actuator/health/${encodeURIComponent(group)}`);
  // A probe that says no answers `503` with its report, which is a reading and not
  // a failure; anything else without a report is.
  if (probe.status !== 200 && probe.status !== 503) {
    failures.push(
      `GET /actuator/health/${group} answered ${probe.status}: ${probe.text.slice(0, 120)}`,
    );
    continue;
  }
  if (probe.body?.status !== 'UP' && probe.body?.status !== 'DOWN') {
    failures.push(
      `GET /actuator/health/${group} does not answer a health report: ${probe.text.slice(0, 120)}`,
    );
  }
}

// A metric is tagged, and `?tag=key:value` narrows the read to the series carrying
// that tag. The stub keeps the same model the registry does, so the endpoint is held
// to the three answers a reader depends on: the labels a series carries, the `400` a
// filter that cannot be read gets, and the `404` one that matches nothing gets.
const requests = await get('/actuator/metrics/linda_http_requests_total');
const total = requests.measurements?.[0]?.value ?? 0;
const tagKeys = (requests.availableTags ?? []).map((tag) => tag.tag);
for (const key of ['application', 'instance', 'method', 'status', 'uri']) {
  if (!tagKeys.includes(key)) {
    failures.push(`GET /actuator/metrics/linda_http_requests_total does not tag \`${key}\``);
  }
}
if (!(total >= 1)) {
  failures.push(`GET /actuator/metrics/linda_http_requests_total counts ${total} requests`);
}
const filtered = await request(
  'GET',
  '/actuator/metrics/linda_http_requests_total?tag=method:GET&tag=status:200',
);
if (filtered.status !== 200) {
  failures.push(
    `a filtered metric read answered ${filtered.status}: ${filtered.text.slice(0, 120)}`,
  );
} else {
  const counted = filtered.body?.measurements?.[0]?.value ?? 0;
  // The filter cannot count more than the whole, and the check's own requests are
  // the ones it counts, so it counts at least itself.
  if (!(counted >= 1 && counted <= total + 2)) {
    failures.push(`the \`method:GET,status:200\` filter counts ${counted} of ${total} requests`);
  }
  const filteredKeys = (filtered.body?.availableTags ?? []).map((tag) => tag.tag);
  if (!filteredKeys.includes('uri')) {
    failures.push('a filtered read stops describing the tags it did not filter on');
  }
}
const unanswered = await request(
  'GET',
  '/actuator/metrics/linda_http_requests_total?tag=uri:/ghost',
);
if (unanswered.status !== 404 || unanswered.body?.error !== 'unknown metric') {
  failures.push(
    `a filter that matches nothing answered ${unanswered.status}: ${unanswered.text.slice(0, 120)}`,
  );
}
for (const [query, complaint] of [
  ['tag=method', 'is not a tag filter'],
  ['tag=method:GET&tag=method:POST', 'is filtered twice'],
]) {
  const malformed = await request('GET', `/actuator/metrics/linda_http_requests_total?${query}`);
  if (malformed.status !== 400 || !malformed.body?.error?.includes(complaint)) {
    failures.push(`\`?${query}\` answered ${malformed.status}: ${malformed.text.slice(0, 120)}`);
  }
}

// A metric the application records itself — here through the listener the example
// installs for `PetSaved` — appears in the listing the first time there is something
// to count, and carries the common tags of the table. That is the difference between
// a number the framework keeps and a number the application keeps.
const saved = await request('POST', '/api/v1/pets', { name: 'Nube', species: 'cat' });
if (saved.status !== 201) {
  failures.push(`POST /api/v1/pets answered ${saved.status}: ${saved.text.slice(0, 120)}`);
} else {
  const application = await request(
    'GET',
    '/actuator/metrics/petclinic_pets_saved_total?tag=application:petclinic',
  );
  const counted = application.body?.measurements?.[0]?.value ?? 0;
  if (application.status !== 200 || !(counted >= 1)) {
    failures.push(
      `the counter the application records is not in the listing after a save: ` +
        `${application.status} ${application.text.slice(0, 120)}`,
    );
  }
}

const ghost = await request('GET', '/actuator/jobs/ghost');
if (ghost.status !== 404 || ghost.body?.error !== 'no job named `ghost` is registered') {
  failures.push(`GET /actuator/jobs/ghost answered ${ghost.status}: ${ghost.text.slice(0, 120)}`);
}

child.kill('SIGTERM');

if (failures.length > 0) {
  console.error(`preview API does not keep its table (${failures.length} problems):`);
  for (const failure of failures) {
    console.error(`  - ${failure}`);
  }
  process.exit(1);
}
console.log(
  `preview API answers all ${answered} declared routes, its ${announcedGroups.length} ` +
    'announced health groups report, its metrics narrow by tag, and the single-job ' +
    'read matches the row the listing publishes',
);
