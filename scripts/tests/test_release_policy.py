import copy
import os
import subprocess
import tempfile
import importlib.util
from pathlib import Path
import unittest


def load(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).resolve().parents[1] / (name + '.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


POLICY = load('commit-policy')
SOURCE = load('release-source')
TESTFLIGHT = load('publish-testflight')


class CommitPolicyTests(unittest.TestCase):
    def test_conventional_headers_and_breaking_changes(self):
        for message in ('feat(player): support repeat', 'fix!: replace the queue API',
                        'perf: reduce allocations\n\nBREAKING CHANGE: configuration format changed',
                        'chore(release): promote main to stable'):
            POLICY.validate_message(message)
        for message in ('Add feature', 'feature: wrong type', 'feat: ', 'fix: 修复播放',
                        'feat: change\nbody without blank line', 'fix: change\n\nBREAKING CHANGE:'):
            with self.subTest(message=message), self.assertRaises(ValueError):
                POLICY.validate_message(message)

    def test_generated_merge_and_revert_require_the_generated_format(self):
        POLICY.validate_message('Merge pull request #1 from owner/branch', generated=True)
        POLICY.validate_message('Revert "fix: change"\n\nThis reverts commit ' + 'a' * 40 + '.', generated=True)
        with self.assertRaises(ValueError):
            POLICY.validate_message('Merge any random text', generated=True)
        with self.assertRaises(ValueError):
            POLICY.validate_message('Merge pull request #1 from owner/branch')

    def test_only_same_repo_release_sync_skips_historical_commits(self):
        pr = {'title': 'chore(release): promote main to stable',
              'head': {'ref': 'main', 'repo': {'full_name': 'owner/musicx'}},
              'base': {'ref': 'release', 'repo': {'full_name': 'owner/musicx'}}}
        commits = [{'sha': 'a' * 40, 'parents': [{}], 'commit': {'message': 'Legacy subject'}}]
        POLICY.validate_pr(pr, commits)
        for field, value in (('ref', 'feature'), ('repo', {'full_name': 'fork/musicx'})):
            changed = copy.deepcopy(pr)
            changed['head'][field] = value
            with self.assertRaises(ValueError):
                POLICY.validate_pr(changed, commits)


class ReleaseSourceTests(unittest.TestCase):
    def setUp(self):
        self.sha = 'a' * 40
        self.run = {'workflow_id': 123, 'path': '.github/workflows/ci-macos.yml', 'status': 'completed',
                    'event': 'push', 'conclusion': 'success', 'repository': {'full_name': 'owner/musicx'},
                    'head_repository': {'full_name': 'owner/musicx'}, 'head_branch': 'main', 'head_sha': self.sha}

    def test_rejects_forks_prs_failed_ci_other_workflows_and_wrong_dispatch_ref(self):
        SOURCE.validate(self.run, 123, 'owner/musicx', self.sha, 'main')
        for key, value in (('head_repository', {'full_name': 'fork/musicx'}), ('event', 'pull_request'),
                           ('conclusion', 'failure'), ('workflow_id', 456), ('path', 'ci.yml'),
                           ('head_branch', 'feature'), ('head_sha', 'main')):
            with self.subTest(key=key), self.assertRaises(ValueError):
                SOURCE.validate({**self.run, key: value}, 123, 'owner/musicx', self.sha)
        with self.assertRaises(ValueError):
            SOURCE.validate(self.run, 123, 'owner/musicx', self.sha, 'release')

    def test_stale_ci_only_enters_retry_recovery(self):
        with self.assertRaises(ValueError):
            SOURCE.validate(self.run, 123, 'owner/musicx', 'b' * 40)
        SOURCE.validate(self.run, 123, 'owner/musicx', 'b' * 40, retry=True)

    def test_relationship_urls_cannot_exfiltrate_apple_token(self):
        self.assertEqual(TESTFLIGHT.api_path('https://api.appstoreconnect.apple.com/v1/builds?a=b'), '/v1/builds?a=b')
        for url in ('https://evil.example/v1/builds', 'http://api.appstoreconnect.apple.com/v1/builds',
                    'https://api.appstoreconnect.apple.com@evil.example/v1/builds'):
            with self.subTest(url=url), self.assertRaises(ValueError):
                TESTFLIGHT.api_path(url)


class MainPreviewTests(unittest.TestCase):
    def test_main_publication_requires_a_successful_same_run_ci(self):
        workflows = Path(__file__).resolve().parents[2] / '.github/workflows'
        release = (workflows / 'release-macos.yml').read_text()
        ci = (workflows / 'ci-macos.yml').read_text()
        queue = (workflows / 'release-queue-macos.yml').read_text()
        self.assertIn('  push:\n    branches: [main]', release)
        self.assertIn('  workflow_call:', ci)
        self.assertNotIn('  push:\n    branches: [main', ci)
        self.assertNotIn('branches: [main', queue)
        gate = release.split('  main-ci:', 1)[1].split('    runs-on:', 1)[0]
        self.assertIn('contents: read', gate)
        self.assertIn('uses: ./.github/workflows/ci-macos.yml', gate)
        self.assertIn('needs: main-ci', gate)
        self.assertIn("needs.main-ci.result == 'success'", gate)
        self.assertIn("github.ref != 'refs/heads/main'", gate)
        self.assertNotIn('secrets:', gate)
        for job in ('build', 'publish'):
            condition = release.split(f'\n  {job}:', 1)[1].split('    if: ', 1)[1].splitlines()[0]
            self.assertIn('!cancelled()', condition)
            self.assertIn("needs.plan.result == 'success'", condition)
            self.assertIn("needs.plan.outputs.release == 'true'", condition)
            if job == 'publish':
                self.assertIn("needs.build.result == 'success'", condition)

    def test_retries_retain_the_decision_even_when_no_release_is_due(self):
        workflow = (Path(__file__).resolve().parents[2] / '.github/workflows/release-macos.yml').read_text()
        plan = workflow.split('\n  plan:', 1)[1].split('\n  build:', 1)[0]
        upload = plan.split('name: release-plan', 1)[0].rsplit('      - if: ', 1)[1]
        self.assertEqual(upload.splitlines()[0], "steps.saved.outputs.exists != 'true'")
        self.assertIn('uses: actions/upload-artifact@', upload)
        self.assertIn('path: target/release-plan/plan.json', plan)
        self.assertIn('artifact-ids: ${{ steps.saved.outputs.id }}', plan)
        for job in ('build', 'publish', 'testflight'):
            condition = workflow.split(f'\n  {job}:', 1)[1].split('    if: ', 1)[1].splitlines()[0]
            self.assertIn("needs.plan.outputs.release == 'true'", condition)

    def test_main_provenance_rejects_mismatched_sha_run_and_branch(self):
        root = Path(__file__).resolve().parents[2]
        release = (root / '.github/workflows/release-macos.yml').read_text()
        check = release.split('id: source', 1)[1].split('run: |', 1)[1].split('\n      - ', 1)[0]
        sha = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip()
        for patch in ({}, {'GITHUB_SHA': '0' * 40}, {'CI_RUN_ID': '2'}, {'GITHUB_REF': 'refs/heads/release'}):
            with self.subTest(patch=patch), tempfile.TemporaryDirectory() as folder:
                output = Path(folder) / 'result'
                env = dict(os.environ, GITHUB_EVENT_NAME='push', GITHUB_RUN_ID='1', CI_RUN_ID='1',
                           GITHUB_REF='refs/heads/main', GITHUB_SHA=sha, GITHUB_OUTPUT=str(output))
                result = subprocess.run(['bash', '-eu', '-c', check], cwd=root, env={**env, **patch})
                self.assertEqual(result.returncode == 0, not patch)
                self.assertEqual(output.exists(), not patch)
                if not patch:
                    self.assertEqual(output.read_text(), f'branch=main\nsource-sha={sha}\n')
