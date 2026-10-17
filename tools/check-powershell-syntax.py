#!/usr/bin/env python3
"""Check the syntax of every PowerShell script in the repository.

The Windows scripts cannot be executed on Linux, so this parses them with the
`tree-sitter-powershell` grammar instead: a missing brace, an unterminated
string or a mangled `param()` block is reported with its line and column before
anyone runs the script on a Windows machine. It is a syntax check, not a
semantic one — `pwsh` still has the last word (the Windows CI job parses the
same files with PowerShell's own parser and runs the smoke tests).

It also catches one mistake the grammar cannot see: ``"$archive.sha256"``. In a
double-quoted string PowerShell reads `.sha256` as a *property* of `$archive`
and interpolates the empty string, so the checksum file ends up being called
`<archive>` instead of `<archive>.sha256` — the script still parses and the bug
only shows up on a Windows machine. The rule here is that member access inside a
string is written explicitly (`"$($file.Length)"`), which is what it means
everywhere in this repository.

The PowerShell embedded in a workflow (`shell: pwsh` steps) is checked too when
`pyyaml` is installed: those blocks only run on GitHub runners, so nothing else
looks at them before a release. Write invocations as `& ./script.ps1`: the
grammar does not read a bare `./script.ps1` and the check says so, while the call
operator is the same thing with the intent written out.

Usage (from the repository root):

    python3 tools/check-powershell-syntax.py            # every .ps1 in the repo
    python3 tools/check-powershell-syntax.py file.ps1   # just these
"""

import pathlib
import re
import sys

REPOSITORY = pathlib.Path(__file__).resolve().parents[1]
SKIP_DIRECTORIES = {'.git', 'node_modules', 'target', 'dist', '.angular'}

# `$variable.identifier` inside a double-quoted string, as PowerShell reads it.
IMPLICIT_MEMBER = re.compile(r'\$[A-Za-z_][A-Za-z0-9_]*\.[A-Za-z_]')
# `$(...)` is explicit and allowed; its contents are not scanned for the above.
EXPLICIT_ACCESS = re.compile(r'\$\((?:[^()]|\([^()]*\))*\)')
# A command line that starts with a relative path, which the grammar refuses.
INVOCATION = re.compile(r'^\s*(?:\./|\.\\)')


def scripts(arguments):
    if arguments:
        return [pathlib.Path(argument) for argument in arguments]
    found = []
    for path in sorted(REPOSITORY.rglob('*.ps1')):
        if SKIP_DIRECTORIES & set(path.parts):
            continue
        found.append(path)
    return found


def workflow_steps():
    """The `run` body of every `shell: pwsh` step in the workflows."""
    try:
        import yaml
    except ImportError:
        print(
            'check-powershell-syntax: no pyyaml, so the workflows are not checked '
            '(install it with `pip install pyyaml`)',
            file=sys.stderr,
        )
        return []
    steps = []
    for path in sorted((REPOSITORY / '.github' / 'workflows').glob('*.yml')):
        document = yaml.safe_load(path.read_text())
        for job_name, job in (document.get('jobs') or {}).items():
            for index, step in enumerate(job.get('steps') or [], 1):
                shell = str(step.get('shell', '')).lower()
                body = step.get('run')
                if shell not in ('pwsh', 'powershell') or not isinstance(body, str):
                    continue
                name = step.get('name', f'step {index}')
                steps.append((f'{path.name}#{job_name}/{name}', body))
    return steps


def walk_errors(node):
    if node.type == 'ERROR' or node.is_missing:
        yield node
        return
    for child in node.children:
        yield from walk_errors(child)


def expandable_strings(node):
    if node.type == 'expandable_string_literal':
        yield node
        return
    for child in node.children:
        yield from expandable_strings(child)


def interpolation_problems(node):
    """The implicit member accesses of every double-quoted string, with lines."""
    for string in expandable_strings(node):
        text = EXPLICIT_ACCESS.sub('', string.text.decode('utf-8', 'replace'))
        for match in IMPLICIT_MEMBER.finditer(text):
            line = string.start_point[0] + 1 + text[: match.start()].count('\n')
            yield line, match.group(0)


def main():
    try:
        import tree_sitter_powershell
        from tree_sitter import Language, Parser
    except ImportError:
        print(
            'check-powershell-syntax: missing `tree-sitter` or `tree-sitter-powershell`; '
            'install them with `pip install tree-sitter tree-sitter-powershell`',
            file=sys.stderr,
        )
        return 2

    parser = Parser(Language(tree_sitter_powershell.language()))

    def problems_of(label, text):
        """Reports every problem in one piece of PowerShell; returns how many."""
        tree = parser.parse(text.encode('utf-8'))
        lines = text.splitlines()
        found = 0
        for node in walk_errors(tree.root_node):
            line, column = node.start_point
            source_line = lines[line] if line < len(lines) else ''
            if INVOCATION.search(source_line):
                # `./script.ps1` is valid PowerShell that the grammar cannot
                # read; `& ./script.ps1` says the same thing and parses, so the
                # fix is a one-character change instead of an unchecked script.
                print(
                    f'{label}:{line + 1}: the grammar cannot parse this invocation; '
                    f'write `& {source_line.strip().split(" ")[0]}`',
                    file=sys.stderr,
                )
            else:
                print(f'{label}:{line + 1}:{column + 1}: syntax error ({node.type})', file=sys.stderr)
            found += 1
        for line, match in interpolation_problems(tree.root_node):
            variable, member = match[1:].split('.', 1)
            print(
                f'{label}:{line}: `{match}` inside a string reads a property; write '
                f'`"${{{variable}}}.{member}"` for text or `"$({match})"` for the property',
                file=sys.stderr,
            )
            found += 1
        return found

    failures = 0
    checked = 0
    for script in scripts(sys.argv[1:]):
        if not script.is_file():
            print(f'{script}: no such file', file=sys.stderr)
            failures += 1
            continue
        checked += 1
        body = script.read_text(encoding='utf-8', errors='replace')
        failures += 1 if problems_of(str(script), body) else 0

    steps = workflow_steps()
    for label, body in steps:
        checked += 1
        failures += 1 if problems_of(label, body) else 0

    print(
        f'powershell: {checked} source(s) checked ({len(steps)} from workflows), '
        f'{failures} with problems'
    )
    return 1 if failures else 0


if __name__ == '__main__':
    sys.exit(main())
