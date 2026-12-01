#!/usr/bin/env python3
"""Deploy an uploaded Pages artifact with an explicit build version.

actions/deploy-pages always uses GITHUB_SHA as the Pages build version. Pages
keys deployments by that version, so a beta and a stable tag on the same
commit shared it and Pages kept serving the first deployment. This script
creates the deployment with the published flatpak-repo commit instead, which
is unique per publication, and waits for its final status.

Environment:
  GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_TOKEN, GITHUB_OUTPUT
  ACTIONS_ID_TOKEN_REQUEST_URL, ACTIONS_ID_TOKEN_REQUEST_TOKEN (id-token: write)
  PAGES_ARTIFACT_ID      numeric ID of the uploaded github-pages artifact
  PAGES_BUILD_VERSION    40-hex commit of the published repository tree
  PAGES_POLL_SECONDS     status poll interval (default 5)
  PAGES_TIMEOUT_SECONDS  overall status timeout (default 600)
"""

import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

FINAL_ERRORS = {"deployment_failed", "deployment_content_failed",
                "deployment_cancelled", "deployment_lost"}
# Like actions/deploy-pages, tolerate a few failed status requests in a row.
MAX_POLL_ERRORS = 10


class RequestFailed(Exception):
    """An API request failed; the message names the endpoint and cause, no secrets."""


def fail(message, code=1):
    print(f"deploy-pages.py: {message}", file=sys.stderr)
    sys.exit(code)


def request(method, url, token, body=None):
    """Send one API request and return its JSON object; raise RequestFailed."""
    endpoint = f"{method} {url.split('?', 1)[0]}"
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(url, data=data, method=method, headers={
        "Accept": "application/vnd.github+json",
        "Authorization": f"Bearer {token}",
        "Content-Type": "application/json",
        "X-GitHub-Api-Version": "2022-11-28",
    })
    try:
        with urllib.request.urlopen(req, timeout=30) as response:
            result = json.load(response)
    except urllib.error.HTTPError as error:
        raise RequestFailed(f"{endpoint} returned HTTP {error.code}{api_message(error)}") from None
    except (urllib.error.URLError, OSError, ValueError) as error:
        raise RequestFailed(f"{endpoint} failed: {type(error).__name__}") from None
    if not isinstance(result, dict):
        raise RequestFailed(f"{endpoint} returned no JSON object")
    return result


def api_message(error):
    """The API's JSON `message` (never a credential), truncated, or nothing."""
    try:
        message = json.loads(error.read() or b"{}").get("message")
    except (OSError, ValueError, AttributeError):
        return ""
    return f": {message[:200]}" if isinstance(message, str) and message else ""


def cancel(status_url, token):
    """Best-effort cancel of a deployment that did not finish."""
    try:
        request("POST", f"{status_url}/cancel", token, {})
        print("Cancelled the unfinished Pages deployment", file=sys.stderr)
    except RequestFailed as error:
        print(f"Could not cancel the Pages deployment: {error}", file=sys.stderr)


def main():
    env = os.environ
    version = env.get("PAGES_BUILD_VERSION", "")
    artifact = env.get("PAGES_ARTIFACT_ID", "")
    if not re.fullmatch(r"[0-9a-f]{40}", version):
        fail("PAGES_BUILD_VERSION must be a 40-hex commit", 2)
    if not re.fullmatch(r"[1-9][0-9]*", artifact):
        fail("PAGES_ARTIFACT_ID must be a positive integer", 2)
    for name in ("GITHUB_API_URL", "GITHUB_REPOSITORY", "GITHUB_TOKEN", "GITHUB_OUTPUT",
                 "ACTIONS_ID_TOKEN_REQUEST_URL", "ACTIONS_ID_TOKEN_REQUEST_TOKEN"):
        if not env.get(name):
            fail(f"{name} is not set", 2)
    try:
        poll = float(env.get("PAGES_POLL_SECONDS", "5"))
        timeout = float(env.get("PAGES_TIMEOUT_SECONDS", "600"))
    except ValueError:
        fail("PAGES_POLL_SECONDS and PAGES_TIMEOUT_SECONDS must be numbers", 2)

    api = env["GITHUB_API_URL"].rstrip("/")
    repo = env["GITHUB_REPOSITORY"]
    token = env["GITHUB_TOKEN"]
    try:
        oidc = request("GET", env["ACTIONS_ID_TOKEN_REQUEST_URL"],
                       env["ACTIONS_ID_TOKEN_REQUEST_TOKEN"]).get("value")
        if not isinstance(oidc, str) or not oidc:
            fail("the OIDC token response has no value")
        created = request("POST", f"{api}/repos/{repo}/pages/deployments", token, {
            "artifact_id": int(artifact),
            "pages_build_version": version,
            "oidc_token": oidc,
        })
    except RequestFailed as error:
        fail(str(error))
    deployment = created.get("id")
    page_url = created.get("page_url")
    if deployment is None or not isinstance(page_url, str):
        fail("the deployment response has no id or page_url")
    print(f"Created Pages deployment {deployment} for build version {version}")

    status_url = f"{api}/repos/{repo}/pages/deployments/{deployment}"
    deadline = time.monotonic() + timeout
    errors = 0
    status = None
    while True:
        try:
            status = request("GET", status_url, token).get("status")
            errors = 0
        except RequestFailed as error:
            errors += 1
            print(f"Status request failed ({errors}/{MAX_POLL_ERRORS}): {error}", file=sys.stderr)
            if errors >= MAX_POLL_ERRORS:
                cancel(status_url, token)
                fail(f"Pages deployment {deployment}: too many failed status requests")
        if status == "succeed":
            break
        if status in FINAL_ERRORS:
            fail(f"Pages deployment {deployment} ended with {status}")
        print(f"Current status: {status}")
        if time.monotonic() >= deadline:
            # A pending deployment would block the next release's deployment.
            cancel(status_url, token)
            fail(f"Pages deployment {deployment} timed out in status {status}")
        time.sleep(poll)

    with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        output.write(f"page_url={page_url}\n")
    print(f"Pages deployment {deployment} succeeded: {page_url}")


if __name__ == "__main__":
    main()
