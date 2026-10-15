#!/usr/bin/env python3
"""Check the test counts the documentation states against the real sources.

The docs annotate modules with their coverage -- `` `linda-core/src/cron.rs` (24
tests) `` -- and those numbers only stay true while a test is not added or
removed. This script reads every claim of that shape, counts `` #[test] `` and
`` #[tokio::test] `` in the file it names and fails when the two disagree, so a
stale number is a CI failure instead of a wrong statement.

Usage (from the repository root):

    python3 tools/check-doc-test-counts.py
"""

import pathlib
import re
import sys

REPOSITORY = pathlib.Path(__file__).resolve().parents[1]
# The documents that describe the suite, including the harness that reports its
# own per-binary totals.
DOCUMENTS = [
    REPOSITORY / 'README.md',
    REPOSITORY / 'instrucciones.md',
    REPOSITORY / 'tools' / 'offline-check' / 'README.md',
    *sorted(REPOSITORY.glob('docs/*.md')),
]

# A backticked Rust file followed by its count: "(24 tests)", "(14 tests, dentro
# del arnés offline)". Anything else in the parentheses is left alone.
CLAIM = re.compile(r'`([A-Za-z0-9_./-]+\.rs)`\s*\((\d+) tests?\b')


def resolve(reference):
    """The file a claim names: a path from the root, or a unique basename.

    A bare basename can be ambiguous (`environment.rs` lives in both
    `linda-core` and `linda-autoconfigure-macros`), so the candidates are
    returned and the caller picks the one the claim counted.
    """
    direct = REPOSITORY / reference
    if direct.is_file():
        return [direct]
    if (REPOSITORY / 'crates' / reference).is_file():
        return [REPOSITORY / 'crates' / reference]
    return [p for p in REPOSITORY.glob(f'crates/**/{reference}') if p.is_file()]


def counted(path):
    text = path.read_text()
    return len(re.findall(r'#\[test\]', text)) + len(re.findall(r'#\[tokio::test', text))


def main():
    failures = 0
    claims = 0
    for document in DOCUMENTS:
        text = document.read_text()
        for match in CLAIM.finditer(text):
            reference, claimed = match.group(1), int(match.group(2))
            candidates = resolve(reference)
            line = text[: match.start()].count('\n') + 1
            if not candidates:
                failures += 1
                print(f'{document.relative_to(REPOSITORY)}:{line}: `{reference}` is not a file')
                continue
            claims += 1
            counts = [(candidate, counted(candidate)) for candidate in candidates]
            if any(real == claimed for _, real in counts):
                # An unambiguous file must match; an ambiguous basename matches
                # when some file with that name holds the claimed count.
                continue
            failures += 1
            detail = ', '.join(
                f'{candidate.relative_to(REPOSITORY)} has {real}'
                for candidate, real in counts
            )
            print(
                f'{document.relative_to(REPOSITORY)}:{line}: '
                f'`{reference}` claims {claimed} tests but {detail}'
            )

    print(f'doc test counts: {claims} claim(s), {failures} wrong')
    return 1 if failures else 0


if __name__ == '__main__':
    sys.exit(main())
