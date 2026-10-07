// Development fallback API for the Petclinic preview.
//
// Mirrors the contract served by `examples/petclinic-rust` (REST CRUD, the Linda
// actuator endpoints, and OpenAPI) so the Angular app can be explored without a
// Rust toolchain. `ng serve` proxies `/api`, `/actuator`, and `/openapi.json`
// here through `proxy.conf.json`.
//
// Usage:
//
//     npm run preview:api    # this process, listening on 127.0.0.1:8080
//
// `PREVIEW_API_HOST=0.0.0.0` exposes it on every interface, which is what a
// sandbox or container preview needs; `PREVIEW_API_PORT` changes the port.
//     npm start              # the Angular dev server on 0.0.0.0:4200
//
// Domain events are counted here too, so the footer total in `/actuator/events`
// moves as you create, update, and delete pets.
import { createServer } from 'node:http';

const PORT = Number(process.env.PREVIEW_API_PORT || 8080);
const HOST = process.env.PREVIEW_API_HOST || '127.0.0.1';
const startedAt = Date.now();
let requestCount = 0;
let savedPets = 0;
let deletedPets = 0;
let refreshCount = 0;
// Stands in for a value an edited `application-dev.toml` would provide: every
// reload flips it, so `POST /actuator/refresh` reports a real change.
let cacheEnabled = false;

const LOG_LEVELS = ['TRACE', 'DEBUG', 'INFO', 'WARN', 'ERROR', 'OFF'];
// Configured (explicit) levels; `null` means "inherit from the parent logger".
const configuredLogLevels = {
  ROOT: 'INFO',
  petclinic_rust: 'DEBUG',
  'petclinic_rust::pets': null,
};

// Stand-in for the condition evaluation report of the Rust example.
const conditionEvaluations = [
  {
    name: 'petclinic.audit-trail',
    condition: 'profile any(["dev"])',
    message: 'active profiles are [dev]',
    matched: true,
  },
  {
    name: 'petclinic.audit-trail',
    condition: 'missing component `petclinic_rust::AuditTrail`',
    message: 'component `petclinic_rust::AuditTrail` is not registered',
    matched: true,
  },
  {
    name: 'demo_dataset',
    condition: 'profile any(["dev", "!prod"])',
    message: 'active profiles are [dev]',
    matched: true,
  },
  {
    name: 'linda.cache',
    condition: 'property `cache.enabled` equals `true`',
    message: 'property `cache.enabled` is not set',
    matched: false,
  },
];

/** One name can carry several evaluations, so entries accumulate per name. */
function groupEvaluations(matched) {
  const grouped = {};
  for (const evaluation of conditionEvaluations) {
    if (evaluation.matched !== matched) continue;
    (grouped[evaluation.name] ??= []).push({
      condition: evaluation.condition,
      message: evaluation.message,
    });
  }
  return grouped;
}

function loggerConfiguration() {
  return configuredLogLevels;
}

/** Resolves the most specific configured ancestor, like `LogRegistry::level_for`. */
function effectiveLogLevel(name) {
  const configured = configuredLogLevels[name];
  if (configured && name !== 'ROOT') return configured;
  const segments = name.split(/::|[.:]/).filter(Boolean);
  while (segments.length > 1) {
    segments.pop();
    const ancestor = configuredLogLevels[segments.join('::')];
    if (ancestor) return ancestor;
  }
  return configuredLogLevels.ROOT;
}

function loggerReport(name) {
  return {
    configuredLevel: configuredLogLevels[name] ?? null,
    effectiveLevel: effectiveLogLevel(name),
  };
}

const pets = [
  { id: 1, name: 'Aurora', species: 'cat' },
  { id: 2, name: 'Bruno', species: 'dog' },
  { id: 3, name: 'Chispa', species: 'rabbit' },
  { id: 4, name: 'Duque', species: 'dog' },
];
let nextId = 5;

function send(response, status, payload, contentType = 'application/json') {
  const body = typeof payload === 'string' ? payload : JSON.stringify(payload);
  response.writeHead(status, {
    'content-type': contentType,
    'content-length': Buffer.byteLength(body),
    'cache-control': 'no-store',
  });
  response.end(body);
}

function problem(response, status, title, detail, errors) {
  send(
    response,
    status,
    {
      type: 'about:blank',
      title,
      status,
      detail,
      ...(errors ? { errors } : {}),
    },
    'application/problem+json',
  );
}

function readJson(request) {
  return new Promise((resolve, reject) => {
    let raw = '';
    request.on('data', (chunk) => {
      raw += chunk;
      if (raw.length > 1_000_000) reject(new Error('payload too large'));
    });
    request.on('end', () => {
      try {
        resolve(raw ? JSON.parse(raw) : {});
      } catch {
        reject(new Error('invalid JSON'));
      }
    });
  });
}

function validatePet(payload) {
  const errors = [];
  const name = typeof payload?.name === 'string' ? payload.name.trim() : '';
  const species = typeof payload?.species === 'string' ? payload.species.trim() : '';
  if (name.length < 2) {
    errors.push({ field: 'name', message: 'name must contain at least 2 characters' });
  }
  if (species.length < 3) {
    errors.push({ field: 'species', message: 'species must contain at least 3 characters' });
  }
  return { errors, pet: { name, species } };
}

function sortedPets() {
  return [...pets].sort(
    (left, right) => left.name.localeCompare(right.name, 'es') || left.id - right.id,
  );
}

function uptimeSeconds() {
  return Math.floor((Date.now() - startedAt) / 1000);
}

const server = createServer(async (request, response) => {
  requestCount += 1;
  const url = new URL(request.url ?? '/', `http://${request.headers.host ?? 'localhost'}`);
  const path = url.pathname.replace(/\/+$/, '') || '/';
  const method = request.method ?? 'GET';

  if (path === '/actuator/health') {
    return send(response, 200, { status: 'UP', components: { uptime: { status: 'UP' } } });
  }
  if (path === '/actuator/health/liveness' || path === '/actuator/health/readiness') {
    return send(response, 200, { status: 'UP', components: {} });
  }
  if (path === '/actuator/info') {
    return send(response, 200, {
      app: { name: 'petclinic-rust', version: '0.1.0' },
      spring: {
        uptime: String(uptimeSeconds()),
        'start-time': String(startedAt),
        profiles: 'dev',
      },
    });
  }
  if (path === '/actuator/beans') {
    // The demo dataset bean is profile-gated on `dev`, which is what the
    // preview runs, so it appears here like in the Rust example.
    return send(response, 200, {
      beans: [
        {
          name: 'pet_controller',
          type: 'petclinic_rust::PetController',
          scope: 'singleton',
          dependencies: ['pet_service'],
        },
        {
          name: 'demo_dataset',
          type: 'petclinic_rust::DemoDataset',
          scope: 'singleton',
          dependencies: [],
        },
        {
          name: 'pet_repository',
          type: 'linda::data::RepositoryHandle<petclinic_rust::Pet, i64>',
          scope: 'singleton',
          dependencies: [],
        },
        {
          name: 'pet_service',
          type: 'petclinic_rust::PetService',
          scope: 'singleton',
          dependencies: ['pet_repository'],
        },
      ],
    });
  }
  if (path === '/actuator/configprops') {
    return send(response, 200, {
      prefixes: [
        {
          prefix: 'cors',
          type: 'petclinic_rust::CorsProperties',
          properties: { 'cors.origins': '' },
        },
      ],
    });
  }
  if (path === '/actuator/env') {
    // Mirrors the Rust example: the profile file overrides the base file for
    // `logging.level`, and an environment variable overrides the address, so the
    // payload shows the override chain of each key with its origin.
    return send(response, 200, {
      activeProfiles: ['dev'],
      propertySources: [
        {
          name: 'linda.environment',
          properties: {
            'server.address': {
              value: '127.0.0.1:9090',
              origin: 'linda.environment',
            },
          },
        },
        {
          name: 'application-dev.toml',
          properties: {
            'application.profile': { value: 'dev', origin: 'application-dev.toml' },
            'cache.enabled': { value: String(cacheEnabled), origin: 'application-dev.toml' },
            'logging.level': { value: 'debug', origin: 'application-dev.toml' },
            'server.address': { value: '0.0.0.0:8080', origin: 'application-dev.toml' },
          },
        },
        {
          name: 'application.toml',
          properties: {
            'application.name': { value: 'petclinic-rust', origin: 'application.toml' },
            'database.url': {
              value: 'sqlite://petclinic.db?mode=rwc',
              origin: 'application.toml',
            },
            'database.password': { value: '****', origin: 'application.toml' },
            'server.address': { value: '0.0.0.0:8080', origin: 'application.toml' },
          },
        },
      ],
    });
  }
  if (path === '/actuator/refresh') {
    if (method !== 'POST') {
      return problem(response, 405, 'Method Not Allowed', 'the refresh endpoint answers POST');
    }
    // The Rust service re-reads its configuration files here; the stub flips the
    // value it reports so the dashboard sees the same payload shape and a change.
    const previous = String(cacheEnabled);
    cacheEnabled = !cacheEnabled;
    refreshCount += 1;
    return send(response, 200, {
      refreshed: true,
      changedKeys: ['cache.enabled'],
      changes: [
        {
          key: 'cache.enabled',
          kind: 'updated',
          previous,
          current: String(cacheEnabled),
          origin: 'application-dev.toml',
        },
      ],
      profilesChanged: false,
      previousProfiles: ['dev'],
      activeProfiles: ['dev'],
      rebound: ['PetclinicProperties'],
      rebindErrors: {},
    });
  }
  if (path === '/actuator/events') {
    return send(response, 200, {
      events: [
        { type: 'petclinic_rust::ApplicationStarted', listeners: 1, publications: 1 },
        { type: 'petclinic_rust::PetDeleted', listeners: 1, publications: deletedPets },
        { type: 'petclinic_rust::PetSaved', listeners: 1, publications: savedPets },
      ],
    });
  }
  if (path === '/actuator/jobs') {
    // Two jobs mirror the Rust example: a fast heartbeat whose run count grows
    // with uptime (so the footer moves) and an inventory job tied to CRUD.
    return send(response, 200, {
      jobs: [
        {
          name: 'heartbeat',
          timing: 'fixedRate',
          intervalMillis: 10000,
          initialDelayMillis: 0,
          state: 'running',
          executions: Math.floor(uptimeSeconds() / 10),
          failures: 0,
          lastDurationMillis: 0,
          lastError: null,
        },
        {
          name: 'pet_inventory',
          timing: 'fixedDelay',
          intervalMillis: 30000,
          initialDelayMillis: 5000,
          state: 'running',
          executions: savedPets + deletedPets,
          failures: 0,
          lastDurationMillis: 1,
          lastError: null,
        },
      ],
    });
  }
  // Loggers mirror the Rust registry: `ROOT` is the default level, the dotted
  // target inherits from the module prefix, and POST changes either in place.
  if (path === '/actuator/conditions') {
    // The audit trail is gated on `dev` plus a missing component, and the web
    // defaults are unconditional, mirroring what the Rust example reports.
    return send(response, 200, {
      contexts: {
        application: {
          positiveMatches: groupEvaluations(true),
          negativeMatches: groupEvaluations(false),
          unconditionalClasses: [],
        },
      },
    });
  }
  if (path === '/actuator/loggers' && method === 'GET') {
    return send(response, 200, {
      levels: LOG_LEVELS,
      loggers: Object.fromEntries(
        Object.keys(loggerConfiguration()).map((name) => [name, loggerReport(name)]),
      ),
    });
  }
  if (path.startsWith('/actuator/loggers/') && method === 'POST') {
    const name = path.slice('/actuator/loggers/'.length);
    if (!Object.hasOwn(loggerConfiguration(), name)) {
      return problem(response, 404, 'Not Found', `no logger named \`${name}\``);
    }
    try {
      const level = (await readJson(request))?.configuredLevel;
      if (level === null || level === undefined) {
        loggerConfiguration()[name] = name === 'ROOT' ? 'INFO' : null;
        return send(response, 204, '');
      }
      const normalized = String(level).toUpperCase();
      if (!LOG_LEVELS.includes(normalized)) {
        return problem(response, 400, 'unknown log level', `\`${level}\` is not a log level`, [
          { field: 'configuredLevel', message: 'use TRACE, DEBUG, INFO, WARN, ERROR, or OFF' },
        ]);
      }
      loggerConfiguration()[name] = normalized;
      return send(response, 204, '');
    } catch {
      return problem(response, 400, 'Bad Request', 'the request body is not valid JSON');
    }
  }
  if (path.startsWith('/actuator/loggers/') && method === 'GET') {
    const name = path.slice('/actuator/loggers/'.length);
    if (!Object.hasOwn(loggerConfiguration(), name)) {
      return problem(response, 404, 'Not Found', `no logger named \`${name}\``);
    }
    return send(response, 200, loggerReport(name));
  }
  if (path === '/actuator/metrics') {
    return send(response, 200, {
      names: [
        'linda_config_refresh_total',
        'linda_http_request_duration_seconds',
        'linda_http_requests_total',
      ],
    });
  }
  if (path === '/actuator/metrics/linda_http_requests_total') {
    return send(response, 200, {
      name: 'linda_http_requests_total',
      kind: 'counter',
      measurements: [{ statistic: 'COUNT', value: requestCount }],
    });
  }
  if (path === '/actuator/metrics/linda_config_refresh_total') {
    return send(response, 200, {
      name: 'linda_config_refresh_total',
      kind: 'counter',
      measurements: [{ statistic: 'COUNT', value: refreshCount }],
    });
  }
  if (path === '/actuator/metrics/linda_http_request_duration_seconds') {
    return send(response, 200, {
      name: 'linda_http_request_duration_seconds',
      kind: 'histogram',
      measurements: [
        { statistic: 'COUNT', value: requestCount },
        { statistic: 'TOTAL_TIME', value: Number((uptimeSeconds() + 0.125).toFixed(3)) },
        { statistic: 'MAX', value: 0.031 },
      ],
      buckets: [{ le: 0.005, count: 0 }, { le: 0.01, count: 1 }, { count: requestCount }],
    });
  }
  if (path.startsWith('/actuator/metrics/')) {
    const name = path.slice('/actuator/metrics/'.length);
    return send(response, 404, { error: 'unknown metric', name });
  }
  if (path === '/actuator/prometheus') {
    const body = [
      '# TYPE linda_http_request_duration_seconds histogram',
      'linda_http_request_duration_seconds_created 0',
      'linda_http_request_duration_seconds_sum 0.125',
      `linda_http_request_duration_seconds_count ${requestCount}`,
      '# TYPE linda_http_requests_total counter',
      `linda_http_requests_total ${requestCount}`,
      '# TYPE linda_config_refresh_total counter',
      `linda_config_refresh_total ${refreshCount}`,
      '',
    ].join('\n');
    return send(response, 200, body, 'text/plain; version=0.0.4; charset=utf-8');
  }
  if (path === '/openapi.json') {
    return send(response, 200, {
      openapi: '3.0.3',
      info: { title: 'Petclinic API', version: '0.1.0' },
      paths: {
        '/api/v1/pets': { get: {}, post: {} },
        '/api/v1/pets/{id}': { get: {}, put: {}, patch: {}, delete: {} },
      },
    });
  }

  if (path === '/api/v1/pets' && method === 'GET') {
    return send(response, 200, sortedPets());
  }
  if (path === '/api/v1/pets' && method === 'POST') {
    try {
      const payload = await readJson(request);
      const { errors, pet } = validatePet(payload);
      if (errors.length > 0) {
        return problem(
          response,
          422,
          'Unprocessable Content',
          'the request body failed validation',
          errors,
        );
      }
      const created = { id: nextId, ...pet };
      nextId += 1;
      savedPets += 1;
      pets.push(created);
      return send(response, 201, created);
    } catch {
      return problem(response, 400, 'Bad Request', 'the request body is not valid JSON');
    }
  }

  const petMatch = path.match(/^\/api\/v1\/pets\/(\d+)$/);
  if (petMatch) {
    const id = Number(petMatch[1]);
    const index = pets.findIndex((pet) => pet.id === id);
    if (method === 'GET') {
      return index === -1
        ? problem(response, 404, 'Not Found', `pet ${id} does not exist`)
        : send(response, 200, pets[index]);
    }
    if (method === 'PUT' || method === 'PATCH') {
      if (index === -1) {
        return problem(response, 404, 'Not Found', `pet ${id} does not exist`);
      }
      try {
        const payload = await readJson(request);
        const { errors, pet } = validatePet(payload);
        if (errors.length > 0) {
          return problem(
            response,
            422,
            'Unprocessable Content',
            'the request body failed validation',
            errors,
          );
        }
        pets[index] = { id, ...pet };
        savedPets += 1;
        return send(response, 200, pets[index]);
      } catch {
        return problem(response, 400, 'Bad Request', 'the request body is not valid JSON');
      }
    }
    if (method === 'DELETE') {
      if (index === -1) {
        return problem(response, 404, 'Not Found', `pet ${id} does not exist`);
      }
      pets.splice(index, 1);
      deletedPets += 1;
      return send(response, 204, '');
    }
  }

  if (path === '/api/v1/pets/admin') {
    return problem(response, 401, 'Unauthorized', 'veterinarian or admin role required');
  }

  return problem(response, 404, 'Not Found', `${method} ${path} is not mapped`);
});

server.listen(PORT, HOST, () => {
  console.log(`Petclinic preview API listening on http://${HOST}:${PORT}`);
});
