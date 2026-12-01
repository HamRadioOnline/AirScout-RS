"""Tests for packaging/flatpak/deploy-pages.py against a local fake GitHub API."""

import http.server
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest

from test_linux import ROOT

SCRIPT = ROOT / "packaging/flatpak/deploy-pages.py"
WORKFLOW = ROOT / ".github/workflows/release-flatpak.yml"
VERSION_SHA = "8" * 40


class FakeGitHub(http.server.BaseHTTPRequestHandler):
    """Serves the OIDC token, Pages deployment creation, status and cancel endpoints.

    Like the real API, the created deployment's id is its build version. A status
    entry that is an int is answered as that HTTP error instead of a status.
    """

    statuses = []
    requests = []
    oidc = {"value": "synthetic-oidc-token"}
    created = None  # None: the normal response; else (code, body)

    def log_message(self, *args):
        pass

    def _send(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        type(self).requests.append(("GET", self.path, dict(self.headers), None))
        if self.path.startswith("/oidc"):
            self._send(200, type(self).oidc)
        elif self.path == f"/repos/example/project/pages/deployments/{VERSION_SHA}":
            status = type(self).statuses.pop(0) if type(self).statuses else "succeed"
            if isinstance(status, int):
                self._send(status, {"message": "Server Error"})
            else:
                self._send(200, {"status": status})
        else:
            self._send(404, {"message": "Not Found"})

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        body = json.loads(self.rfile.read(length) or b"{}")
        type(self).requests.append(("POST", self.path, dict(self.headers), body))
        if self.path == "/repos/example/project/pages/deployments":
            if type(self).created:
                self._send(*type(self).created)
            else:
                self._send(200, {"id": body.get("pages_build_version"),
                                 "page_url": "https://example.test/project/",
                                 "status_url": "unused"})
        elif self.path == f"/repos/example/project/pages/deployments/{VERSION_SHA}/cancel":
            self._send(200, {})
        else:
            self._send(404, {"message": "Not Found"})


class PagesDeployTests(unittest.TestCase):
    def setUp(self):
        FakeGitHub.statuses = []
        FakeGitHub.requests = []
        FakeGitHub.oidc = {"value": "synthetic-oidc-token"}
        FakeGitHub.created = None
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FakeGitHub)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.api = f"http://127.0.0.1:{self.server.server_address[1]}"
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.output = Path(tmp.name) / "github_output"
        self.output.write_text("")

    def deploy(self, version=VERSION_SHA, artifact="1234", drop=()):
        env = dict(os.environ,
                   GITHUB_API_URL=self.api, GITHUB_REPOSITORY="example/project",
                   GITHUB_TOKEN="synthetic-token", GITHUB_OUTPUT=str(self.output),
                   ACTIONS_ID_TOKEN_REQUEST_URL=f"{self.api}/oidc?api-version=2.0",
                   ACTIONS_ID_TOKEN_REQUEST_TOKEN="synthetic-request-token",
                   PAGES_ARTIFACT_ID=artifact, PAGES_BUILD_VERSION=version,
                   PAGES_POLL_SECONDS="0", PAGES_TIMEOUT_SECONDS="5")
        for name in drop:
            env.pop(name, None)
        return subprocess.run([sys.executable, "-I", str(SCRIPT)], env=env,
                              text=True, capture_output=True, timeout=30)

    def test_deploys_with_the_given_build_version(self):
        FakeGitHub.statuses = ["deployment_queued", "deployment_in_progress", "succeed"]
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stderr)
        posts = [r for r in FakeGitHub.requests if r[0] == "POST"]
        self.assertEqual(len(posts), 1)
        body = posts[0][3]
        self.assertEqual(body, {"artifact_id": 1234, "pages_build_version": VERSION_SHA,
                                "oidc_token": "synthetic-oidc-token"})
        self.assertEqual(posts[0][2]["Authorization"], "Bearer synthetic-token")
        oidc = [r for r in FakeGitHub.requests if r[1].startswith("/oidc")]
        self.assertEqual(oidc[0][2]["Authorization"], "Bearer synthetic-request-token")
        self.assertIn("page_url=https://example.test/project/", self.output.read_text())
        self.assertNotIn("synthetic-oidc-token", result.stdout + result.stderr)
        self.assertNotIn("synthetic-token", result.stdout + result.stderr)

    def cancelled(self):
        return [r for r in FakeGitHub.requests if r[1].endswith("/cancel")]

    def assert_no_secret(self, result):
        for secret in ("synthetic-oidc-token", "synthetic-token", "synthetic-request-token"):
            self.assertNotIn(secret, result.stdout + result.stderr)

    def test_status_errors_are_retried(self):
        FakeGitHub.statuses = [502, 503, "deployment_in_progress", "succeed"]
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("page_url=", self.output.read_text())

    def test_too_many_status_errors_fail_and_cancel(self):
        FakeGitHub.statuses = [502] * 10
        result = self.deploy()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("too many failed status requests", result.stderr)
        self.assertEqual(len(self.cancelled()), 1)
        self.assert_no_secret(result)

    def test_failed_creation_reports_the_api_message(self):
        FakeGitHub.created = (400, {"message": "Deployment request failed due to in progress deployment"})
        result = self.deploy()
        self.assertEqual(result.returncode, 1)
        self.assertIn("HTTP 400: Deployment request failed due to in progress deployment",
                      result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        self.assert_no_secret(result)

    def test_creation_without_page_url_fails(self):
        FakeGitHub.created = (200, {"id": VERSION_SHA})
        result = self.deploy()
        self.assertEqual(result.returncode, 1)
        self.assertIn("no id or page_url", result.stderr)

    def test_oidc_response_without_value_fails(self):
        FakeGitHub.oidc = {}
        result = self.deploy()
        self.assertEqual(result.returncode, 1)
        self.assertIn("OIDC token response has no value", result.stderr)
        self.assertEqual([r for r in FakeGitHub.requests if r[0] == "POST"], [])

    def test_missing_environment_is_a_usage_error(self):
        for name in ("GITHUB_TOKEN", "ACTIONS_ID_TOKEN_REQUEST_URL", "GITHUB_OUTPUT"):
            with self.subTest(name=name):
                result = self.deploy(drop=(name,))
                self.assertEqual(result.returncode, 2, result.stderr)

    def test_final_error_status_fails(self):
        FakeGitHub.statuses = ["deployment_in_progress", "deployment_failed"]
        result = self.deploy()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("deployment_failed", result.stderr)
        self.assertNotIn("page_url=", self.output.read_text())

    def test_temporary_error_status_keeps_polling(self):
        FakeGitHub.statuses = ["deployment_attempt_error", "succeed"]
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_never_finishing_deployment_times_out(self):
        FakeGitHub.statuses = ["deployment_in_progress"] * 100000
        env_result = self.deploy()
        self.assertNotEqual(env_result.returncode, 0)
        self.assertIn("timed out", env_result.stderr)
        self.assertEqual(len(self.cancelled()), 1)

    def test_rejects_invalid_inputs(self):
        for version, artifact in (("27f337a", "1234"), ("g" * 40, "1234"),
                                  (VERSION_SHA, "abc"), (VERSION_SHA, "")):
            with self.subTest(version=version, artifact=artifact):
                result = self.deploy(version, artifact)
                self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(FakeGitHub.requests, [])

    def test_workflow_deploys_the_published_repository_commit(self):
        # Pages keys a deployment by its build version. A beta and a stable tag on
        # the same commit would share GITHUB_SHA, and Pages kept serving the first
        # deployment. The published flatpak-repo commit is unique per publication.
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertNotIn("actions/deploy-pages@", workflow)
        self.assertIn("pages_version: ${{ steps.pages-tree.outputs.sha }}", workflow)
        self.assertIn("pages_artifact: ${{ steps.pages-upload.outputs.artifact_id }}", workflow)
        deploy = workflow.split("\n  deploy:\n", 1)[1].split("\n  verify-pages:\n", 1)[0]
        self.assertIn("PAGES_BUILD_VERSION: ${{ needs.publish.outputs.pages_version }}", deploy)
        self.assertIn("PAGES_ARTIFACT_ID: ${{ needs.publish.outputs.pages_artifact }}", deploy)
        self.assertIn("python3 -I packaging/flatpak/deploy-pages.py", deploy)


if __name__ == "__main__":
    unittest.main()
