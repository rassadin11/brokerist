# Brokerist

Персональный аналитический терминал для Windows в разработке. Цель — изучать российские акции и облигации, следить за BTC/USDT и ETH/USDT и вести свои портфели. Сейчас в репозитории есть каркас Rust, консольная команда вывода версии и план разработки.

## Первый запуск

Нужны Git, Python 3.10+ и стабильный Rust с Cargo, rustfmt и Clippy. В PowerShell из корня проекта выполни команды.

```powershell
python scripts/task.py verify
cargo run -p brokerist
```

## Как начать в новом чате

Открой основную папку Brokerist на чистой main. Для координатора выбери GPT-6.3 Astra High. Модели и очередь описаны в [docs/agents.md](docs/agents.md), процедура приёмки — в [docs/review.md](docs/review.md). Для первой группы подойдёт такое поручение.

> Прочитай AGENTS.md, docs/agents.md, docs/review.md, docs/product.md, docs/plan.md и docs/decisions. Распредели T001–T005 между субагентами в отдельных рабочих деревьях с учётом доступных слотов. Используй модели и уровни рассуждения из таблицы ролей. Сразу после самопроверки каждой карточки назначай независимого ревьюера. Покажи результаты до слияния.

## Как поручить одну карточку

На чистой main с сохранённым в Git планом выбери READY. Ниже пример для первой карточки. Для автономных тестов прототипа T021–T025 также понадобится Node.js.

```powershell
python scripts/task.py list
python scripts/task.py start T001
```

Открой выведенную папку `.worktrees/T001` как отдельный проект в новом чате. Передай агенту текст ниже. Для следующей задачи замени номер.

> Прочитай AGENTS.md и tasks/T001.md. Выполни только T001 в текущем рабочем дереве. Проверь критерии приёмки, заполни reports/T001.md, запусти проверки, покажи результат и оставшиеся риски. Не сливай ветку в main.

Каждой задаче соответствует собственная ветка и рабочая папка. Файлы в основной папке останутся прежними до слияния. Если сессия прервалась, открой ту же папку, повторно запускать start не нужно.

## Приёмка

В папке задачи исполнитель проверяет изменения, включая новые файлы. После заполнения отчёта он фиксирует результат в своей ветке. Команды ниже приведены для T001.

```powershell
git status --short
git diff
python scripts/task.py verify
python scripts/task.py check T001
git add -- docs/sources/market/ reports/T001.md
git diff --cached --check
git diff --cached
git commit -m "T001 Российские бумаги и история котировок"
```

Затем независимый ревьюер проверяет результат по [регламенту](docs/review.md), выполняет `python scripts/task.py review T001`, заполняет созданный reviews/T001.md и фиксирует его отдельным коммитом. После APPROVED и проверки совместимости координатор выполняет следующие команды из основной папки при наличии поручения на слияние. При ошибке остановись. Если main успела измениться, обнови ветку задачи от main и повтори проверки и ревью. Удаляй рабочее дерево только после успешного слияния и проверок.

```powershell
git diff main...task/T001
python scripts/task.py premerge T001
python scripts/task.py merge T001
python scripts/task.py verify
python scripts/task.py list
git worktree remove .worktrees/T001
git branch -d task/T001
```

Автономные тесты процесса запускаются командой `python -m unittest discover -s tests/workflow -v`. Они создают временные Git-репозитории с вымышленными задачами.

[План](docs/plan.md) · [Правила для агентов](AGENTS.md) · [Требования](docs/product.md) · [Архитектура](docs/decisions/002-desktop.md) · [Данные](docs/decisions/003-data.md)
