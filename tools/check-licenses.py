#!/usr/bin/env python3
"""Check that every dependency in the resolved graph is permissively licensed.

`cargo deny` is the tool for this when a network is available, but it needs a
configuration file and its own binary, and the licences it reads come from the
same manifests `cargo metadata` already resolves. This script reads that JSON
directly, so the whole audit is reproducible offline:

* every external package must declare a licence (`license` or `license_file`);
* its SPDX expression is evaluated with SPDX semantics -- `OR` offers the
  licensee a choice, so an expression passes when any of its branches is
  permissive (`r-efi` declares `MIT OR Apache-2.0 OR LGPL-2.1-or-later` and
  ships under MIT as soon as you pick that branch), while `AND` demands every
  branch and the legacy `MIT/Apache-2.0` slash spelling is read as an `OR`;
* a copyleft family (`GPL`, `AGPL`, `SSPL`, `EUPL`, `CDDL`, ...) only fails
  when no permissive alternative branch exists, so the message says what is
  wrong instead of "unknown id".

workspace members are path packages without a `source`, and their licences are
the workspace's own; they are counted apart and not audited here.

Usage (from the repository root):

    python3 tools/check-licenses.py                     # resolves the graph
    python3 tools/check-licenses.py --metadata meta.json  # checks a saved one
    python3 tools/check-licenses.py --self-test          # evaluates fixtures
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
# and therefore never belong in a branch a dependency forces on this work: they
# only fail an expression when no permissive alternative branch exists.
COPYLEFT = ('GPL', 'SSPL', 'EUPL', 'CDDL', 'OSL-', 'CPAL', 'RPL-', 'APSL', 'Sleepycat')


def license_ids(expression):
    """The licence identifiers of an SPDX expression, without the exceptions.

    ``(MIT OR Apache-2.0) AND Unicode-3.0`` is three ids; the ``WITH
    LLVM-exception`` suffix of a licence is not one of them. The parentheses are
    blanked first so a closing one does not swallow the ``AND`` beside it, and
    the ``/`` separator is read too: cargo still writes the legacy
    ``MIT/Apache-2.0`` spelling older manifests declare. Used for the summary
    count of distinct licences seen, including the branches nobody picks.
    """
    ids = []
    for chunk in re.split(r'\s+AND\s+|\s+OR\s+|/', expression.replace('(', ' ').replace(')', ' ')):
        chunk = chunk.strip()
        if not chunk:
            continue
        ids.append(re.split(r'\s+WITH\s+', chunk)[0])
    return ids


def evaluate(expression):
    """Evaluate an SPDX 2.0 licence expression with its boolean semantics.

    Returns ``(ok, failing)``: ``ok`` says whether the expression leaves the
    licensee a permissive choice, and ``failing`` is the set of leaf
    identifiers responsible when it does not (empty when ``ok``). ``OR`` is a
    choice, so it passes when any branch passes; ``AND`` passes only when every
    branch does; a ``WITH`` exception refines a licence without changing which
    licence it is; the legacy ``/`` of older manifests separates dual licences
    and is read as ``OR``.
    """
    tokens = re.findall(r'\(|\)|\bAND\b|\bOR\b|\bWITH\b|/|[^\s()/]+', expression)
    position = 0

    def peek():
        return tokens[position] if position < len(tokens) else None

    def take(expected=None):
        nonlocal position
        token = peek()
        position += 1
        if expected is not None and token != expected:
            raise ValueError(f'expected `{expected}`, found `{token}`')
        return token

    def allowed(identifier):
        if any(family in identifier for family in COPYLEFT):
            return False
        return identifier in ALLOWED

    def atom():
        token = take()
        if token == '(':
            ok, failing = disjunction()
            take(')')
            return ok, failing
        if token in ('AND', 'OR', 'WITH', None):
            raise ValueError(f'expected a licence identifier, found `{token}`')
        identifier = token
        if peek() == 'WITH':
            take()
            take()  # the exception refines, never replaces, the licence
        return allowed(identifier), set() if allowed(identifier) else {identifier}

    def conjunction():
        ok, failing = atom()
        while peek() == 'AND':
            take()
            branch_ok, branch_failing = atom()
            ok = ok and branch_ok
            failing |= branch_failing
        return ok, failing

    def disjunction():
        ok, failing = conjunction()
        while peek() in ('OR', '/'):
            take()
            branch_ok, branch_failing = conjunction()
            ok = ok or branch_ok
            failing |= branch_failing
        return ok, failing

    ok, failing = disjunction()
    if position != len(tokens):
        raise ValueError(f'unexpected `{tokens[position]}` after the expression')
    return ok, (set() if ok else failing)


def describe(identifier):
    if any(family in identifier for family in COPYLEFT):
        return f'`{identifier}` is a copyleft licence'
    return (f'`{identifier}` is not in the allowlist; '
            'review it and add it to tools/check-licenses.py if it is permissive')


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
        seen.update(license_ids(expression))
        try:
            ok, failing = evaluate(expression)
        except ValueError as error:
            found.append((name, f'malformed licence expression `{expression}` ({error})'))
            continue
        for identifier in sorted(failing):
            found.append((name, f'{describe(identifier)} ({expression})'))
    return found, len(external), seen


def resolve_metadata(path):
    if path is not None:
        return json.loads(path.read_text())['packages']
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


def self_test():
    """Fixture expressions pinned to the semantics the audit depends on."""
    cases = [
        # (expression, ok, because)
        ('MIT OR Apache-2.0 OR LGPL-2.1-or-later', True, 'r-efi: MIT branch is permissive'),
        ('MIT', True, 'single permissive id'),
        ('MIT/Apache-2.0', True, 'legacy slash spelling is an OR'),
        ('Apache-2.0 WITH LLVM-exception', True, 'WITH does not change the licence'),
        ('(MIT OR Apache-2.0) AND Unicode-DFS-2016', True, 'every AND branch is permissive'),
        ('MPL-2.0 AND MIT', True, 'MPL-2.0 is allowlisted weak copyleft'),
        ('GPL-3.0-only OR AGPL-3.0-only', False, 'no permissive branch to pick'),
        ('MIT AND GPL-2.0-only', False, 'the AND limb forces copyleft'),
        ('LGPL-2.1-or-later', False, 'a lone copyleft id has no alternative branch'),
        ('Sleepycat', False, 'a copyleft family name on its own'),
        ('MIT AND (GPL-2.0-only OR Apache-2.0)', True, 'the OR inside the AND limb still offers a permissive choice'),
        ('MIT AND (GPL-2.0-only OR AGPL-3.0-only)', False, 'both OR branches are copyleft'),
    ]
    failures = 0
    for expression, expected, because in cases:
        try:
            ok, failing = evaluate(expression)
        except ValueError as error:
            print(f'FAIL {expression!r}: {error}')
            failures += 1
            continue
        if ok != expected:
            print(f'FAIL {expression!r}: expected ok={expected} ({because}), got ok={ok}, failing={sorted(failing)}')
            failures += 1
        else:
            print(f'ok   {expression!r} -> {ok} ({because})')
    print(f'self-test: {len(cases) - failures}/{len(cases)} cases pass')
    return 1 if failures else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        '--metadata',
        type=pathlib.Path,
        help='check a saved `cargo metadata` JSON instead of resolving the graph',
    )
    parser.add_argument(
        '--self-test',
        action='store_true',
        help='evaluate fixture expressions and exit',
    )
    arguments = parser.parse_args()

    if arguments.self_test:
        return self_test()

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
