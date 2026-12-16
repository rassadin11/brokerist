"""Brokerist task workflow. Python 3.10+, standard library."""
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)
FIELDS = ("Изменения", "Проверки и результаты", "Ограничения", "Передача")
REVIEW_FIELDS = ("Критерии приёмки", "Проверки и результаты", "Замечания", "Риски и вывод")
VERDICTS = ("APPROVED", "CHANGES_REQUESTED", "BLOCKED")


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


def validate_sections(body, path, fields):
    require("TODO" not in body, f"{path}: остались TODO")
    for field in fields:
        sections = re.findall(r"^## " + field + r"\n(.*?)(?=^## |\Z)", body, re.M | re.S)
        require(len(sections) == 1 and sections[0].strip(), f"{path}: {field}")


def metadata(body, name):
    values = re.findall(r"^" + name + r":[ \t]*(.*)$", body, re.M)
    require(len(values) == 1 and values[0].strip(), f"Ожидается одно поле «{name}»")
    return values[0].strip()


def validate_report(body, path):
    validate_sections(body, path, FIELDS)
    return metadata(body, "Исполнитель")


def changed_files(start, *end):
    names = git("diff", "--name-only", "--no-renames", "-z", start, *end)
    return set(filter(None, names.split("\0")))


def check_approval(key, tip, author):
    path = f"reviews/{key}.md"
    parents = git("show", "-s", "--format=%P", tip).split()
    require(len(parents) == 1 and changed_files(parents[0], tip) == {path},
            f"{key}: последний коммит должен менять только {path}")
    body = git("show", f"{tip}:{path}")
    require(body.startswith(f"# Ревью {key}\n"), f"{path}: неверная карточка")
    validate_sections(body, path, REVIEW_FIELDS)
    require(metadata(body, "Коммит") == parents[0], f"{key}: ревью устарело")
    require(metadata(body, "Ревьюер").casefold() != author.casefold(),
            f"{key}: исполнитель не может одобрить свою работу")
    verdict = metadata(body, "Вердикт")
    require(verdict in VERDICTS, f"{path}: неизвестный вердикт")
    require(verdict == "APPROVED", f"{key}: {verdict}")


def accepted(key, ref):
    report = f"reports/{key}.md"
    author = validate_report(git("show", f"{ref}:{report}"), report)
    # При обычном слиянии последний коммит первой линии — слияние в main.
    # Его второй родитель должен быть коммитом независимого ревью.
    entry = git("log", "-1", "--first-parent", "--format=%H %P", ref, "--",
                report, f"reviews/{key}.md").split()
    require(len(entry) in (2, 3), f"{key}: нет истории приёмки")
    tip = entry[2] if len(entry) == 3 else entry[0]
    require(not git("diff", "--name-only", tip, ref, "--", report, f"reviews/{key}.md"),
            f"{key}: файлы приёмки изменены при слиянии")
    check_approval(key, tip, author)


def check(key, base, tasks, tip=None):
    _, needs, paths = tasks[key]
    report = f"reports/{key}.md"
    review = f"reviews/{key}.md"
    start = git("merge-base", base, tip or "HEAD")
    for dep in needs:
        accepted(dep, start)
    end = [tip] if tip else []
    changed = changed_files(start, *end)
    if not tip:
        changed.update(filter(None, git("ls-files", "--others", "--exclude-standard", "-z").split("\0")))
        if review in changed:
            require(not git("status", "--porcelain", "--", review),
                    f"{review}: файл изменяет только ревьюер")
    require(report in changed, f"Missing {report}")
    body = git("show", f"{tip}:{report}") if tip else Path(report).read_text(encoding="utf-8")
    author = validate_report(body, report)
    changed.remove(report)
    changed.discard(review)  # Ранее зафиксированный раунд не считается реализацией.
    require(changed, "No implementation changes")
    for name in sorted(changed):
        require(any(name.startswith(p) if p.endswith("/") else name == p for p in paths)
                or name == "Cargo.lock" and any(p.endswith("/Cargo.toml") for p in changed),
                f"Outside scope: {name}")
    git("diff", "--check", start, *end)
    print(key, "scope and report OK")
    return author


def clean_branch(branch):
    require(git("branch", "--show-current") == branch, f"Ожидается ветка {branch}")
    require(not git("status", "--porcelain"), "Сначала сохрани изменения в рабочем дереве")


def begin_review(key, tasks):
    clean_branch(f"task/{key}")
    check(key, "main", tasks)
    target = Path(f"reviews/{key}.md")
    # Предыдущий раунд сохранён в Git. Незакоммиченный текст не перезаписываем.
    require(not target.is_symlink(), target)
    if target.exists():
        git("ls-files", "--error-unmatch", "--", str(target))
    template = Path("reviews/template.md").read_text(encoding="utf-8")
    target.write_text(template.replace("<ID>", key).replace("<SHA>", git("rev-parse", "HEAD")),
                      encoding="utf-8")
    print(target)


def premerge(key, tasks):
    clean_branch("main")
    require(not Path(f"reports/{key}.md").exists(), f"{key}: уже в main")
    branch = f"refs/heads/task/{key}"
    tip = git("rev-parse", "--verify", branch)
    for tree in git("worktree", "list", "--porcelain", "-z").split("\0\0"):
        fields = tree.split("\0")
        if f"branch {branch}" in fields:
            folder = fields[0].removeprefix("worktree ")
            require(not git("-C", folder, "status", "--porcelain"),
                    f"{key}: в дереве задачи есть несохранённые изменения")
    require(git("merge-base", "HEAD", tip) == git("rev-parse", "HEAD"),
            f"{key}: обнови ветку от main, повтори проверки и ревью")
    author = check(key, "HEAD", tasks, tip)
    check_approval(key, tip, author)
    print(key, "APPROVED", tip)
    return tip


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
    if len(args) == 2 and args[1] in tasks and args[0] in ("review", "premerge", "merge"):
        command, key = args
        if command == "review":
            begin_review(key, tasks)
        else:
            tip = premerge(key, tasks)
            if command == "merge":
                # Сливаем проверенный объект, даже если указатель ветки уже переместился.
                print(git("merge", "--no-ff", tip, "-m", f"Принята {key}"))
        return
    require(args == ["list"] or (len(args) == 2 and args[0] == "start" and args[1] in tasks),
            "Usage: python scripts/task.py list | start T001 | check T001 [base] | verify | "
            "review T001 | premerge T001 | merge T001")
    branches = set()
    if (ROOT / ".git").exists():
        require(git("branch", "--show-current") == "main" or args == ["list"] and os.getenv("GITHUB_ACTIONS"), "Run list/start from main")
        branches = set(git("branch", "--format=%(refname:short)").splitlines())
    done = set()
    for key, (title, needs, _) in tasks.items():
        branch = f"task/{key}"
        report = Path(f"reports/{key}.md")
        missing = sorted(set(needs) - done)
        if report.exists() or Path(f"reviews/{key}.md").exists():
            require(not git("status", "--porcelain", "--", report.as_posix(), f"reviews/{key}.md"),
                    f"{key}: незафиксированные файлы приёмки в main")
            accepted(key, "HEAD")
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
            template = f"# {key}\n\nИсполнитель: TODO\n" + "".join(f"\n## {s}\n\nTODO\n" for s in FIELDS)
            (dest / report).write_text(template, encoding="utf-8")
            print(dest)
            return


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
