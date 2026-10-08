// Checks that the preview API publishes the same endpoint table as the framework.
//
// The dashboard's Endpoints panel is only honest while the stub's table and
// `linda_core::endpoints::ACTUATOR_ENDPOINTS` agree: ids, paths, methods, order,
// and descriptions. Keeping the two in sync by hand lasts until someone edits
// one of them, so this script compares them and fails with the difference.
//
// Usage:
//
//     npm run check:endpoints
//
// It reads the Rust source with a small pattern instead of compiling it, which is
// the point: the check has to run where the Rust toolchain is not.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const rustPath = fileURLToPath(
  new URL('../../../crates/linda-core/src/endpoints.rs', import.meta.url),
);
const stubPath = fileURLToPath(new URL('./preview-api.mjs', import.meta.url));

const rust = readFileSync(rustPath, 'utf8');
const stub = readFileSync(stubPath, 'utf8');

/** Every `id`/`path`/`methods`/`description` group of a source, in file order. */
function entriesOf(source, pattern) {
  return [...source.matchAll(pattern)].map((match) =>
    JSON.stringify({
      id: match[1],
      path: match[2],
      methods: match[3],
      description: match[4],
    }),
  );
}

const rustTable = rust.slice(
  rust.indexOf('pub const ACTUATOR_ENDPOINTS'),
  rust.indexOf('#[cfg(test)]'),
);
const stubTable = stub.slice(
  stub.indexOf('const actuatorEndpoints = ['),
  stub.indexOf('/** The index document'),
);

const rustEntries = entriesOf(
  rustTable,
  /id: "([^"]+)",\s*path: "([^"]+)",\s*methods: "([^"]+)",\s*description: "([^"]+)",/g,
);
const stubEntries = entriesOf(
  stubTable,
  /id: '([^']+)',\s*path: '([^']+)',\s*methods: '([^']+)',\s*description: '([^']+)'/g,
);

if (rustEntries.length === 0 || stubEntries.length === 0) {
  console.error(
    `no endpoint table found: rust=${rustEntries.length} entries, stub=${stubEntries.length} entries`,
  );
  process.exit(1);
}

const differences = [];
for (let index = 0; index < Math.max(rustEntries.length, stubEntries.length); index += 1) {
  if (rustEntries[index] !== stubEntries[index]) {
    differences.push(
      `  #${index}\n    framework: ${rustEntries[index] ?? '<missing>'}\n    preview:   ${stubEntries[index] ?? '<missing>'}`,
    );
  }
}

if (differences.length > 0) {
  console.error(
    `the preview endpoint table differs from ACTUATOR_ENDPOINTS (${differences.length} of ${rustEntries.length}):\n${differences.join('\n')}`,
  );
  process.exit(1);
}

console.log(
  `endpoint tables agree: ${rustEntries.length} endpoints, same ids, paths, methods, and descriptions`,
);
