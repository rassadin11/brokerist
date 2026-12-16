"""Автономные проверки регламента на вымышленных карточках и временных репозиториях."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]


class ReviewWorkflow(unittest.TestCase):
    def command(self, *args, cwd=None, fail=False):
        result = subprocess.run(args, cwd=cwd or self.root, env=self.env,
                                capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(result.returncode == 0, not fail, (args, result.stdout, result.stderr))
        return result.stdout.strip() if not fail else result.stderr

    def git(self, *args, **kwargs):
        return self.command("git", *args, **kwargs)

    def task(self, *args, **kwargs):
        return self.command(sys.executable, "scripts/task.py", *args, **kwargs)

    def commit(self, cwd):
        self.git("add", ".", cwd=cwd)
        self.git("commit", "-qm", "Тест", cwd=cwd)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(PYTHONUTF8="1", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.invalid")
        for path in ("scripts/task.py", "reviews/template.md", ".gitignore", ".gitattributes"):
            (self.root / path).parent.mkdir(exist_ok=True)
            shutil.copyfile(ROOT / path, self.root / path)
        (self.root / "tasks").mkdir()
        for key, dep in (("T001", "-"), ("T002", "T001")):
            (self.root / f"tasks/{key}.md").write_text(
                f"# Пример\nDepends: {dep}\nScope: docs/{key}.md\n", encoding="utf-8")
        self.commit(self.root)
        self.work = self.implement("T001")
        self.review = self.work / "reviews/T001.md"

    def implement(self, key):
        work = Path(self.task("start", key))
        report = work / f"reports/{key}.md"
        report.write_text(report.read_text(encoding="utf-8").replace("TODO", "worker"),
                          encoding="utf-8")
        (work / "docs").mkdir(exist_ok=True)
        (work / f"docs/{key}.md").write_text("Пример\n", encoding="utf-8")
        self.task("check", key, cwd=work)
        self.commit(work)
        return work

    def decide(self, verdict="APPROVED", reviewer="other", key="T001", work=None):
        work = work or self.work
        self.task("review", key, cwd=work)
        path = work / f"reviews/{key}.md"
        body = path.read_text(encoding="utf-8")
        self.assertIn(self.git("rev-parse", "HEAD", cwd=work), body)
        body = body.replace("Ревьюер: TODO", f"Ревьюер: {reviewer}")
        body = body.replace("Вердикт: TODO", f"Вердикт: {verdict}").replace("TODO", "Проверено")
        path.write_text(body, encoding="utf-8")
        self.commit(work)

    def test_approval_and_dependent_task(self):
        self.decide()
        draft = self.work / "docs/T001.md"
        original = draft.read_bytes()
        draft.write_text("Незавершённое исправление\n", encoding="utf-8")
        self.assertIn("несохранённые", self.task("premerge", "T001", fail=True))
        draft.write_bytes(original)
        self.task("premerge", "T001")
        self.task("merge", "T001")
        status = self.task("list")
        self.assertIn("T001 DONE", status)
        self.assertIn("T002 READY", status)
        second = self.implement("T002")
        self.decide(key="T002", work=second)
        self.task("merge", "T002")
        self.assertIn("T002 DONE", self.task("list"))

    def test_missing_draft_wrong_author_and_invalid_verdict(self):
        before = self.git("rev-parse", "HEAD")
        self.task("merge", "T001", fail=True)
        self.task("review", "T001", cwd=self.work)
        self.task("review", "T001", cwd=self.work, fail=True)
        self.task("check", "T001", cwd=self.work, fail=True)
        self.commit(self.work)
        self.assertIn("TODO", self.task("premerge", "T001", fail=True))
        self.decide(reviewer="WORKER")
        self.assertIn("исполнитель", self.task("merge", "T001", fail=True))
        self.decide("OK")
        self.assertIn("неизвестный", self.task("merge", "T001", fail=True))
        self.assertEqual(before, self.git("rev-parse", "HEAD"))

    def test_revision_requires_new_approval(self):
        for verdict in ("BLOCKED", "CHANGES_REQUESTED"):
            self.decide(verdict)
            self.assertIn(verdict, self.task("merge", "T001", fail=True))
        self.decide()
        old = self.review.read_text(encoding="utf-8")
        (self.work / "docs/T001.md").write_text("Исправление\n", encoding="utf-8")
        self.commit(self.work)
        self.task("merge", "T001", fail=True)
        self.review.write_text(old + "\nДополнение\n", encoding="utf-8")
        self.commit(self.work)
        self.assertIn("устарело", self.task("merge", "T001", fail=True))
        self.decide()
        self.task("premerge", "T001")

    def test_approval_cannot_include_other_changes(self):
        self.task("review", "T001", cwd=self.work)
        text = self.review.read_text(encoding="utf-8").replace("TODO", "APPROVED")
        self.review.write_text(text, encoding="utf-8")
        (self.work / "docs/T001.md").write_text("Подмена\n", encoding="utf-8")
        self.commit(self.work)
        self.assertIn("только reviews/T001.md", self.task("merge", "T001", fail=True))

    def test_scope_and_updated_main(self):
        (self.work / "docs/foreign.md").write_text("Вне задачи\n", encoding="utf-8")
        self.assertIn("Outside scope", self.task("check", "T001", cwd=self.work, fail=True))
        self.commit(self.work)
        self.assertIn("Outside scope", self.task("review", "T001", cwd=self.work, fail=True))
        (self.root / "other.md").write_text("Изменения в main\n", encoding="utf-8")
        self.commit(self.root)
        self.assertIn("обнови ветку", self.task("merge", "T001", fail=True))

    def test_unreviewed_report_does_not_unlock_dependency(self):
        self.git("merge", "--no-ff", "task/T001", "-m", "Обход регламента")
        self.task("list", fail=True)
        self.task("start", "T002", fail=True)

    def test_merge_cannot_change_review(self):
        self.decide()
        self.git("merge", "--no-ff", "--no-commit", "task/T001")
        (self.root / "reviews/T001.md").write_text("Подмена\n", encoding="utf-8")
        self.commit(self.root)
        self.assertIn("изменены при слиянии", self.task("list", fail=True))
