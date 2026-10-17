#!/usr/bin/env python3
"""Offline regression tests for the release driver; never calls real cargo."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


def package(name, dependencies=(), publish=None):
    return dict(name=name, publish=publish, dependencies=[
        dict(name=dependency, path='/fake/' + dependency) for dependency in dependencies
    ])


class PublishTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.log = self.directory / 'calls.jsonl'
        self.env = dict(os.environ, PATH=str(self.directory) + os.pathsep + os.environ['PATH'],
                        CALL_LOG=str(self.log), FAIL_CRATE='')
        cargo = self.directory / 'cargo'
        cargo.write_text('''#!/usr/bin/env python3
import json, os, sys
args = sys.argv[1:]
with open(os.environ['CALL_LOG'], 'a') as log:
    log.write(json.dumps(args) + '\\n')
if args[0] == 'metadata':
    print(os.environ['METADATA'])
elif os.environ.get('FAIL_CRATE') and args[args.index('-p') + 1] == os.environ['FAIL_CRATE']:
    print('simulated cargo failure', file=sys.stderr)
    sys.exit(9)
''')
        cargo.chmod(0o755)
        self.metadata([package('app', ['core']), package('core'), package('demo', publish=[])])

    def metadata(self, packages):
        self.env['METADATA'] = json.dumps(dict(packages=packages))

    def run_script(self, *args):
        return subprocess.run(['bash', str(ROOT / 'tools/publish-crates.sh'), *args],
                              env=self.env, capture_output=True, text=True, timeout=15)

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()]

    def test_default_only_lists_files_in_dependency_order(self):
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls()[1:], [
            ['package', '-p', 'core', '--list'], ['package', '-p', 'app', '--list']])

    def test_execute_and_resume(self):
        result = self.run_script('--execute', '--from', 'app', '--sleep', '0')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls()[1:], [['publish', '-p', 'app']])

    def test_dry_run_does_not_publish(self):
        result = self.run_script('--dry-run', '--allow-dirty')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls()[1:], [
            ['publish', '-p', 'core', '--dry-run', '--allow-dirty'],
            ['publish', '-p', 'app', '--dry-run', '--allow-dirty']])

    def test_failed_package_runs_once_and_stops(self):
        self.env['FAIL_CRATE'] = 'core'
        result = self.run_script()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('simulated cargo failure', result.stderr)
        self.assertEqual(self.calls()[1:], [['package', '-p', 'core', '--list']])

    def test_failed_publish_stops_and_reports_resume(self):
        self.env['FAIL_CRATE'] = 'core'
        result = self.run_script('--execute', '--sleep', '0')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('--from core', result.stderr)
        self.assertEqual(self.calls()[1:], [['publish', '-p', 'core']])

    def test_resume_is_literal_not_regex(self):
        result = self.run_script('--execute', '--from', '.*')
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(len(self.calls()), 1)

    def test_cycle_fails_before_any_package(self):
        self.metadata([package('app', ['core']), package('core', ['app'])])
        result = self.run_script()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('ciclo', result.stderr)
        self.assertEqual(len(self.calls()), 1)

    def test_empty_graph_fails(self):
        self.metadata([package('demo', publish=[])])
        result = self.run_script()
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(len(self.calls()), 1)

    def test_invalid_arguments_never_call_cargo(self):
        for args in [('--sleep', '-1'), ('--sleep',), ('--from',), ('--unknown',)]:
            with self.subTest(args=args):
                self.assertEqual(self.run_script(*args).returncode, 2)
                self.assertFalse(self.log.exists())


if __name__ == '__main__':
    unittest.main()
