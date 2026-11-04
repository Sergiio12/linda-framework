#!/usr/bin/env python3
"""Check that every dependency in the resolved graph is permissively licensed.

`cargo deny` is the tool for this when a network is available, but it needs a
configuration file and its own binary, and the licences it reads come from the
same manifests `cargo metadata` already resolves. This script reads that JSON
directly, so the whole audit is reproducible offline:

* every external package must declare a licence (`license` or `license_file`);
* every identifier in its SPDX expression must appear in the allowlist below --
  a licence nobody reviewed is a failure, not a warning;
* a copyleft family (`GPL`, `AGPL`, `LGPL`, `SSPL`, `EUPL`, `CDDL`, ...) fails
  on its own name, so the message says what is wrong instead of "unknown id".

workspace members are path packages without a `source`, and their licences are
the workspace's own; they are counted apart and not audited here.

Usage (from the repository root):

    python3 tools/check-licenses.py                     # resolves the graph
    python3 tools/check-licenses.py --metadata meta.json  # checks a saved one
"""

import argparse
import json
import os
import pathlib
import re
import subprocess
import sys

REPOSITORY = pathlib.Path(__file__).resolve().parents[1]

# The identifiers a dependency may carry: permissive licences, the public-domain
# dedications, the data/unicode families, and MPL-2.0. Anything else has to be
# reviewed by a human and added here on purpose, which is the point -- the list is
# the review record. Kept in sync with the paragraph in docs/testing-y-desarrollo.md.
#
# MPL-2.0 is the one weak copyleft here (`webpki-roots`, the Mozilla root store
# that rustls reads): its obligations stay inside the files it covers, so it can
# be linked into this MIT/Apache-2.0 work without relicensing it.
#
# `LicenseRef-ring` is ring's own SPDX reference (ring 0.17+, the crypto backend
# rustls links): an ISC-style permissive licence for the whole crate plus
# permissively-licensed third-party code (the OpenSSL-derived parts were
# removed in 0.17). Reviewing and allowlisting it on purpose is exactly the
# record this list is: the alternative -- banning `ring` -- would mean giving
# up TLS.
ALLOWED = {
    '0BSD',
    'Apache-2.0',
    'BSD-2-Clause',
    'BSD-3-Clause',
    'BSL-1.0',
    'CC0-1.0',
    'CDLA-Permissive-2.0',
    'ISC',
    'MIT',
    'MIT-0',
    'MPL-2.0',
    'Unicode-3.0',
    'Unicode-DFS-2016',
    'Unlicense',
    'Zlib',
    'LicenseRef-ring',
}

# Families that relicense the whole work (or the whole file, for the `L` ones)
# and therefore never belong in a dependency graph published under MIT/Apache-2.0.
COPYLEFT = ('GPL', 'SSPL', 'EUPL', 'CDDL', 'OSL-', 'CPAL', 'RPL-', 'APSL', 'Sleepycat')


def license_ids(expression):
    """The licence identifiers of an SPDX expression, without the exceptions.

    ``(MIT OR Apache-2.0) AND Unicode-3.0`` is three ids; the ``WITH
    LLVM-exception`` suffix of a licence is not one of them. The parentheses are
    blanked first so a closing one does not swallow the ``AND`` beside it, and
    the ``/`` separator is read too: cargo still writes the legacy
    ``MIT/Apache-2.0`` spelling older manifests declare.
    """
    ids = []
    for chunk in re.split(r'\s+AND\s+|\s+OR\s+|\s*/\s*', expression.replace('(', ' ').replace(')', ' ')):
        chunk = chunk.strip()
        if not chunk:
            continue
        ids.append(re.split(r'\s+WITH\s+', chunk)[0])
    return ids


def problems(packages):
    """Every complaint, as ``(package, message)``, plus the counts to report."""
    external = [package for package in packages if package.get('source')]
    seen = set()
    found = []
    for package in sorted(external, key=lambda package: package['name']):
        name = package['name']
        expression = package.get('license')
        if not expression:
            if package.get('license_file'):
                continue
            found.append((name, 'declares neither `license` nor `license_file`'))
            continue
        for identifier in license_ids(expression):
            seen.add(identifier)
            if any(family in identifier for family in COPYLEFT):
                found.append((name, f'`{identifier}` is a copyleft licence ({expression})'))
            elif identifier not in ALLOWED:
                found.append(
                    (name, f'`{identifier}` is not in the allowlist ({expression}); '
                           'review it and add it to tools/check-licenses.py if it is permissive')
                )
    return found, len(external), seen


def resolve_metadata(path):
    if path is not None:
        return json.loads(pathlib.Path(path).read_text())['packages']
    # The same resolution `cargo build` does, so the graph audited here is the
    # graph that ships. Every crate here is published as a library, so the
    # workspace commits no Cargo.lock and cargo resolves (and writes one) on the
    # spot; `--locked` would refuse to run for that reason. With no network,
    # `--offline` (or CARGO_NET_OFFLINE) resolves against the vendored registry.
    result = subprocess.run(
        ['cargo', 'metadata', '--format-version', '1'],
        cwd=REPOSITORY,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        raise SystemExit('cargo metadata failed: cannot audit the dependency graph')
    return json.loads(result.stdout)['packages']


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        '--metadata',
        type=pathlib.Path,
        help='check a saved `cargo metadata` JSON instead of resolving the graph',
    )
    arguments = parser.parse_args()

    found, external, seen = problems(resolve_metadata(arguments.metadata))
    in_actions = os.environ.get('GITHUB_ACTIONS') == 'true'
    for name, message in found:
        print(f'{name}: {message}')
        if in_actions:
            # A workflow annotation, so the offending package shows up in the
            # run's annotation feed (and its API) next to the failing step
            # instead of only inside a log nobody re-reads.
            print(f'::error title=licence:{name}::{name}: {message}')
    print(
        f'licenses: {external} external package(s), {len(seen)} distinct licence(s), '
        f'{len(found)} problem(s)'
    )
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
