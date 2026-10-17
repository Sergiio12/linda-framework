#!/usr/bin/env python3
"""Check that the framework is a distributable library, not a workspace with a demo inside.

The framework is published as twelve crates; the demo in `examples/petclinic-rust`
is an application that consumes them. That separation is what makes the library
distributable, and it is easy to lose by accident: adding the demo back to the
workspace, or writing a dependency as a bare `path` (which `cargo publish`
refuses, because the published manifest has to name a version), breaks it
silently until someone tries to publish.

The checks, all against the manifests cargo itself reads:

* every workspace member lives under `crates/`: the published library is the
  framework and nothing else;
* every dependency between members declares a version -- in `cargo metadata` a
  bare path dependency shows up as `*`, which is exactly what cannot be
  published;
* the entries of `[workspace.dependencies]` that name framework crates carry the
  workspace version, so bumping it in one place does not leave stale pins;
* the demo is outside the workspace, declares its own, and asks for the framework
  by version like any other consumer.

Usage (from the repository root):

    python3 tools/check-library-packaging.py            # manifest checks
    python3 tools/check-library-packaging.py --package  # and `cargo package` per crate

`--package` is the real proof: it asks cargo to build each published artifact from
its rewritten manifest. It needs the dependency registry, so it runs in CI and
wherever the crates can be resolved.
"""

import argparse
import json
import pathlib
import subprocess
import sys
import tomllib

REPOSITORY = pathlib.Path(__file__).resolve().parents[1]
DEMO = REPOSITORY / 'examples' / 'petclinic-rust'


def metadata(manifest=None):
    command = ['cargo', 'metadata', '--no-deps', '--format-version', '1']
    if manifest is not None:
        command += ['--manifest-path', str(manifest)]
    try:
        result = subprocess.run(command, cwd=REPOSITORY, capture_output=True, text=True)
    except FileNotFoundError:
        raise SystemExit(
            'check-library-packaging: no `cargo` on PATH; install Rust '
            '(https://rustup.rs) to read the manifests'
        )
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        raise SystemExit('check-library-packaging: `cargo metadata` failed')
    return json.loads(result.stdout)


def checks():
    """Every complaint, as a string, plus the counts to report."""
    found = []
    library = metadata()
    root_manifest = tomllib.loads((REPOSITORY / 'Cargo.toml').read_text())
    library_version = root_manifest['workspace']['package']['version']

    # 1. The workspace is the library.
    members = {member.split('#')[-1].split('@')[0]: member for member in library['workspace_members']}
    by_name = {package['name']: package for package in library['packages']}
    for name, package in sorted(by_name.items()):
        manifest_path = pathlib.Path(package['manifest_path']).relative_to(REPOSITORY)
        if not manifest_path.parts[0] == 'crates':
            found.append(f'{name} is a workspace member at {manifest_path}: the library is `crates/` only')

    # 2. Nothing the library publishes depends on the demo.
    demo_member = any('petclinic' in member for member in members)
    if demo_member:
        found.append('examples/petclinic-rust is a member of the library workspace again')

    # 3. Member-to-member dependencies declare a version.
    member_names = set(by_name)
    for name, package in sorted(by_name.items()):
        for dependency in package['dependencies']:
            if dependency['name'] not in member_names:
                continue
            if dependency.get('req') in (None, '', '*'):
                found.append(
                    f'{name} depends on {dependency["name"]} without a version: `cargo publish` '
                    f'cannot rewrite a bare path; use `{dependency["name"]}.workspace = true`'
                )

    # 4. The workspace pins carry the workspace version.
    for entry, spec in sorted(root_manifest.get('workspace', {}).get('dependencies', {}).items()):
        if entry not in member_names or not isinstance(spec, dict):
            continue
        if 'version' not in spec:
            found.append(
                f'[workspace.dependencies] {entry} has no version: it would break '
                f'`cargo publish` for every crate that uses it'
            )
        elif spec['version'] != library_version:
            found.append(
                f'[workspace.dependencies] {entry} pins {spec["version"]} but the workspace is '
                f'{library_version}'
            )

    # 5. The demo consumes the library like a user would.
    if DEMO.is_dir():
        demo = metadata(DEMO / 'Cargo.toml')
        demo_package = demo['packages'][0]
        if pathlib.Path(demo['workspace_root']) != DEMO:
            found.append('examples/petclinic-rust does not declare its own [workspace]')
        if demo_package.get('publish') != []:
            found.append('examples/petclinic-rust is publishable; an application is not a library')
        for dependency in demo_package['dependencies']:
            if not dependency['name'].startswith('linda'):
                continue
            if dependency.get('req') in (None, '', '*'):
                found.append(
                    f'petclinic-rust asks for {dependency["name"]} without a version: it is the '
                    f'example other people copy into their Cargo.toml'
                )
    else:
        found.append('examples/petclinic-rust is missing: there is no example of consuming the library')

    return found, len(by_name), library_version


def package_check():
    """`cargo package` per publishable crate: the artifact builds from its manifest."""
    found = []
    library = metadata()
    publishable = [
        package
        for package in library['packages']
        if package.get('publish') != []
    ]
    for package in sorted(publishable, key=lambda package: package['name']):
        result = subprocess.run(
            ['cargo', 'package', '-p', package['name'], '--allow-dirty'],
            cwd=REPOSITORY,
            capture_output=True,
            text=True,
        )
        if result.returncode != 0:
            tail = '\n'.join(result.stderr.strip().splitlines()[-4:])
            found.append(f'`cargo package -p {package["name"]}` failed:\n{tail}')
    return found, len(publishable)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        '--package',
        action='store_true',
        help='also run `cargo package` for every publishable crate (needs the registry)',
    )
    arguments = parser.parse_args()

    found, members, version = checks()
    for message in found:
        print(message, file=sys.stderr)

    packaged = None
    if arguments.package:
        package_found, packaged = package_check()
        for message in package_found:
            print(message, file=sys.stderr)
        found += package_found

    packaged_note = '' if packaged is None else f', {packaged} packaged'
    print(
        f'library packaging: {members} member(s) at {version}{packaged_note}, '
        f'{len(found)} problem(s)'
    )
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
