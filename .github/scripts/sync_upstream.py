"""Propose official main to the optimization branch without rewriting either history.

GPL-3.0-or-later. Original fork maintenance tooling; upstream source attribution is
preserved by the Git history. Authentication is supplied by GitHub's standard token.
"""
import json
import os
import subprocess

UPSTREAM = "https://github.com/larpcity/larp.git"
BASE = "integration/optimization"
HEAD = "sync/upstream-main"


def run(*args, check=True, input=None):
    return subprocess.run(args, input=input, text=True, capture_output=True, check=check)


def git(*args, check=True):
    return run("git", *args, check=check)


def api(repo, path, method="GET", data=None):
    command = ["gh", "api", f"repos/{repo}/{path}", "--method", method]
    if data is not None:
        command += ["--input", "-"]
    result = run(*command, input=json.dumps(data) if data is not None else None)
    return json.loads(result.stdout) if result.stdout.strip() else None


def sync(repo):
    if repo != "bashhie/larp":
        raise ValueError("this workflow is only configured for the verified personal fork")
    origin = git("remote", "get-url", "origin").stdout.strip().removesuffix(".git")
    if origin != f"https://github.com/{repo}":
        raise ValueError("origin does not match the verified fork")
    git("fetch", "--no-tags", UPSTREAM, "refs/heads/main:refs/remotes/official/main")
    git("fetch", "--no-tags", "origin", f"refs/heads/{BASE}:refs/remotes/origin/{BASE}")
    latest = git("rev-parse", "refs/remotes/official/main").stdout.strip()
    base = git("rev-parse", f"refs/remotes/origin/{BASE}").stdout.strip()
    if git("merge-base", "--is-ancestor", latest, base, check=False).returncode == 0:
        print(f"Official upstream {latest} is already included; no pull request needed.")
        return
    previous = git("ls-remote", "--heads", "origin", f"refs/heads/{HEAD}").stdout.strip()
    if previous:
        git("fetch", "--no-tags", "origin", f"refs/heads/{HEAD}:refs/remotes/origin/{HEAD}")
        if git("merge-base", "--is-ancestor", f"refs/remotes/origin/{HEAD}", latest, check=False).returncode:
            raise RuntimeError("sync branch diverged from official main; no branch was overwritten")
    # A regular push rejects races and non-fast-forward changes. The integration
    # branch is never a push destination, and no force option is used.
    git("push", "origin", f"{latest}:refs/heads/{HEAD}")
    common = git("merge-base", base, latest).stdout.strip()
    commits = git("log", "--reverse", "--format=%h %s", f"{common}..{latest}").stdout.strip()
    changed = git("diff", "--stat", common, latest).stdout.strip()
    merged = git("merge-tree", "--write-tree", "--name-only", base, latest, check=False)
    if merged.returncode not in (0, 1):
        raise RuntimeError("could not determine merge conflicts; review the synchronization branch manually")
    conflicts = []
    if merged.returncode == 1:
        conflicts = merged.stdout.split("\n\n", 1)[0].splitlines()[1:]
    body = (
        f"Official upstream commit range: `{common}..{latest}`.\n\n"
        f"This proposes the commits on [larpcity/larp main](https://github.com/larpcity/larp/compare/{common}...{latest}) "
        f"for `{BASE}`. Existing optimization commits remain on that branch. "
        "Nothing is merged automatically.\n\n"
        f"```text\n{commits[:30000]}\n```\n\nChange summary:\n\n```text\n{changed[:15000]}\n```\n"
    )
    if conflicts:
        body += "\nMerge conflicts require review:\n\n" + "\n".join(f"- `{name}`" for name in conflicts) + "\n"
    owner = repo.split("/", 1)[0]
    pulls = api(repo, f"pulls?state=open&head={owner}%3A{HEAD.replace('/', '%2F')}&base={BASE.replace('/', '%2F')}")
    data = {"title": f"Sync official main through {latest[:12]}", "body": body}
    if pulls:
        pull = api(repo, f"pulls/{pulls[0]['number']}", "PATCH", data)
    else:
        pull = api(repo, "pulls", "POST", {**data, "head": HEAD, "base": BASE})
    print(pull["html_url"])
    if conflicts:
        print("Conflicting files: " + ", ".join(conflicts))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as output:
            output.write(f"Upstream range: `{common}..{latest}`\n\n{pull['html_url']}\n")
            if conflicts:
                output.write("\nConflicts:\n" + "\n".join(f"- `{name}`" for name in conflicts) + "\n")


if __name__ == "__main__":
    sync(os.environ["GH_REPO"])
