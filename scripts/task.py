"""Brokerist task workflow. Python 3.10+, standard library."""
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)
FIELDS = ("Изменения", "Проверки и результаты", "Ограничения", "Передача")


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def git(*args):
    return subprocess.check_output(["git", *args]).decode("utf-8").strip("\n")


def catalog():
    tasks = {}
    for path in sorted(Path("tasks").glob("T[0-9]*.md")):
        key = path.stem
        require(re.fullmatch(r"T\d{3}", key), path)
        title, deps, scope, *_ = path.read_text(encoding="utf-8").splitlines()
        require(deps.startswith("Depends: ") and scope.startswith("Scope: "), path)
        needs = [] if deps == "Depends: -" else deps.split()[1:]
        paths = scope.split()[1:]
        require(paths and all(p.startswith(("apps/", "crates/", "docs/", "tests/"))
                              and ".." not in p for p in paths), path)
        require(set(needs) <= tasks.keys(), f"{key}: dependency missing or out of order")
        tasks[key] = (title, needs, paths)
    require(tasks, "Empty catalog")
    return tasks


def validate_report(path):
    body = path.read_text(encoding="utf-8")
    for field in FIELDS:
        match = re.search(r"^## " + field + r"\n(.*?)(?=^## |\Z)", body, re.M | re.S)
        require(match and match[1].strip() and "TODO" not in match[1], f"{path}: {field}")


def check(key, base, tasks):
    _, needs, paths = tasks[key]
    report = f"reports/{key}.md"
    start = git("merge-base", base, "HEAD")
    for dep in needs:
        git("cat-file", "-e", f"{start}:reports/{dep}.md")
    changed = set()
    for args in [("diff", "--name-only", "--no-renames", "-z", start),
                 ("ls-files", "--others", "--exclude-standard", "-z")]:
        changed.update(filter(None, git(*args).split("\0")))
    require(report in changed and Path(report).is_file(), f"Missing {report}")
    validate_report(Path(report))
    changed.remove(report)
    require(changed, "No implementation changes")
    for name in sorted(changed):
        require(any(name.startswith(p) if p.endswith("/") else name == p for p in paths)
                or name == "Cargo.lock" and any(p.endswith("/Cargo.toml") for p in changed),
                f"Outside scope: {name}")
    git("diff", "--check", start)
    print(key, "scope and report OK")


def main():
    tasks = catalog()
    args = sys.argv[1:]
    if args == ["verify"]:
        for cmd in ["cargo fmt --all -- --check",
                    "cargo clippy --workspace --all-targets --locked -- -D warnings",
                    "cargo test --workspace --locked"]:
            subprocess.run(cmd.split(), check=True)
        return
    if args and args[0] == "check" and len(args) in (2, 3) and args[1] in tasks:
        check(args[1], args[2] if len(args) == 3 else "main", tasks)
        return
    require(args == ["list"] or (len(args) == 2 and args[0] == "start" and args[1] in tasks),
            "Usage: python scripts/task.py list | start T001 | check T001 [base] | verify")
    branches = set()
    if (ROOT / ".git").exists():
        require(git("branch", "--show-current") == "main" or args == ["list"] and os.getenv("GITHUB_ACTIONS"), "Run list/start from main")
        branches = set(git("branch", "--format=%(refname:short)").splitlines())
    done = set()
    for key, (title, needs, _) in tasks.items():
        branch = f"task/{key}"
        report = Path(f"reports/{key}.md")
        missing = sorted(set(needs) - done)
        if report.exists():
            validate_report(report)
            require(not missing, f"{key}: missing {missing}")
            done.add(key)
            state = "DONE"
        elif branch in branches:
            state = "ACTIVE"
        elif missing:
            state = "WAIT " + ",".join(missing)
        else:
            state = "READY"
        if args == ["list"]:
            print(f"{key} {state:22} {title[2:]}")
        elif args[1] == key:
            require(state == "READY", state)
            require("main" in branches, "Initialize and commit main first")
            require(not git("status", "--porcelain"), "Commit or set aside changes first")
            dest = ROOT / ".worktrees" / key
            git("worktree", "add", "-b", branch, str(dest), "main")
            (dest / report).parent.mkdir(exist_ok=True)
            template = f"# {key}\n" + "".join(f"\n## {s}\n\nTODO\n" for s in FIELDS)
            (dest / report).write_text(template, encoding="utf-8")
            print(dest)
            return


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
