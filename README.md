# Brokerist

Персональный аналитический терминал для Windows в разработке. Цель — изучать российские акции и облигации, следить за BTC/USDT и ETH/USDT и вести свои портфели. Сейчас в репозитории есть каркас Rust, консольная команда вывода версии и план разработки.

## Первый запуск

Нужны Git, Python 3.10+ и стабильный Rust с Cargo, rustfmt и Clippy. В PowerShell из корня проекта выполни команды.

```powershell
python scripts/task.py verify
cargo run -p brokerist
```

## Как поручить задачу нейросети

На чистой main с сохранённым в Git планом выбери READY. Ниже пример для первой карточки. Для автономных тестов прототипа T021–T025 также понадобится Node.js.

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
git commit -m "T001 Российские бумаги и история котировок"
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

[План](docs/plan.md) · [Правила для агентов](AGENTS.md) · [Требования](docs/product.md) · [Архитектура](docs/decisions/002-desktop.md) · [Данные](docs/decisions/003-data.md)
