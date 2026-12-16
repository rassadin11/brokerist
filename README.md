# Brokerist

Каркас приложения для анализа фондового рынка на Rust. Первый этап — получить из локального CSV отчёт по одному инструменту. Сейчас бинарник выводит только версию. Импорт и расчёты запланированы.

## Первый запуск

Нужны Git, Python 3.10+ и стабильный Rust с Cargo, rustfmt и Clippy. В PowerShell из корня проекта один раз создай исходный снимок, если репозиторий ещё не создан. Перед коммитом проверь список файлов.

```powershell
git init -b main
git add .
git status --short
git commit -m "Инициализация Brokerist"
python scripts/task.py verify
cargo run -p brokerist
```

## Как поручить задачу нейросети

В основной папке выполни команды по очереди.

```powershell
python scripts/task.py list
python scripts/task.py start T001
```

Открой выведенную папку `.worktrees/T001` как отдельный проект в новом чате. Передай агенту текст ниже. Для следующей задачи замени номер.

> Прочитай AGENTS.md и tasks/T001.md. Выполни только T001 в текущем рабочем дереве. Проверь критерии приёмки, заполни reports/T001.md, запусти проверки, покажи результат и оставшиеся риски. Не сливай ветку в main.

Каждой задаче соответствует собственная ветка и рабочая папка. Файлы в основной папке останутся прежними до слияния. Если сессия прервалась, открой ту же папку, повторно запускать start не нужно.

## Приёмка

В папке задачи проверь изменения, включая новые файлы. Сохрани их в ветке, если агент ещё не создал коммит.

```powershell
git status --short
git diff
python scripts/task.py verify
python scripts/task.py check T001
git add .
git diff --cached
git commit -m "T001 Модель дневной свечи"
```

После ревью из основной папки выполни по очереди. При ошибке остановись. Если main успела измениться, сначала обнови ветку задачи из main и повтори проверки. Удаляй рабочее дерево только после успешного слияния и проверок.

```powershell
git diff main...task/T001
git merge --no-ff task/T001 -m "Принята T001"
python scripts/task.py verify
python scripts/task.py list
git worktree remove .worktrees/T001
git branch -d task/T001
```

[План](docs/plan.md) · [Правила для агентов](AGENTS.md) · [Формат данных](docs/format.md) · [Архитектура](docs/decisions/001-workspace.md)
