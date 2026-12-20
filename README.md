# Brokerist

Персональный аналитический терминал для Windows в разработке. Цель проекта — изучать российские акции и облигации, следить за BTC/USDT и ETH/USDT и вести несколько портфелей.

**В `main` приняты T001–T025.** [Откройте прототип](docs/design/company-flow/index.html) из локальной копии репозитория в браузере. В нём графики, финансы и калькулятор работают на вымышленных примерах. [Следующий этап T026–T043](docs/windows-market.md) охватывает сборку Brokerist.exe, загрузку рыночных данных и установку на чистой Windows.

[Текущая реализация и результаты проверок](docs/implementation.md) · [План](docs/plan.md) · [Требования к продукту](docs/product.md) · [Архитектурные решения](docs/decisions/)

## Как продолжить в новом чате

Открой корень репозитория на чистой `main`. Для координатора выбери GPT-6.3 Astra High. Проверь очередь через `python scripts/task.py list`. В начале этапа независимы [T026](tasks/T026.md) и [T027](tasks/T027.md).

Пример поручения на первую пару карточек

> Прочитай AGENTS.md, docs/agents.md, docs/review.md, docs/plan.md, docs/windows-market.md, docs/product.md и docs/decisions/. Проверь ветку, чистоту дерева и очередь. Выполни T026 и T027 параллельно при статусе READY по назначениям этапа Windows. Для каждой карточки организуй независимое ревью и проверку совместимости. Покажи результат перед слиянием в main.

## Запуск и проверки

Нужны Git, Python 3.10+ и стабильный Rust с Cargo, rustfmt и Clippy. Для тестов прототипа нужны Node.js 22 и Chrome. Проверки приложения Windows добавятся в [T026](tasks/T026.md). Выполни в PowerShell из корня проекта.

```powershell
git status --short --branch
python scripts/task.py list
python scripts/task.py verify
cargo run -p brokerist
cargo doc --workspace --no-deps
```

Команда `verify` проверяет форматирование, запускает Clippy и тесты Rust. После сборки документации открой `target/doc/brokerist_domain/index.html` или `target/doc/brokerist_analytics/index.html`. Тесты процесса приёмки запускаются отдельно командой `python -m unittest discover -s tests/workflow -v` во временных Git-репозиториях.

## Работа с карточкой

1. **Координатор** проверяет [правила](AGENTS.md), [назначения](docs/agents.md) и статус задачи. Для T026 со статусом `READY` на чистой `main` запускает `python scripts/task.py start T026`. Команда создаёт ветку `task/T026`, рабочую папку и заготовку отчёта. Исполнителю передают выведенный путь.
2. **Исполнитель** работает в этой папке в пределах `Scope`, выполняет проверки карточки, `cargo fmt --all`, `python scripts/task.py verify` и `python scripts/task.py check T026`. Проверяет diff и новые файлы, фиксирует реализацию вместе с отчётом и передаёт полный SHA.
3. **Независимый ревьюер** проверяет указанный SHA в чистом дереве задачи по [регламенту](docs/review.md). Создаёт заключение командой `python scripts/task.py review T026` и фиксирует только `reviews/T026.md` отдельным коммитом.
4. **Координатор** проверяет совместимость и актуальность одобрения. Слияние выполняет только по поручению владельца. При изменении `main` обновляет ветку задачи, повторяет проверки и независимое ревью.

### Приёмка на чистой `main`

После `APPROVED` и разрешения на слияние выполняй команды по одной. При первой ошибке остановись. Рабочую папку и ветку можно убрать после успешных проверок.

```powershell
git diff main...task/T026
python scripts/task.py premerge T026
python scripts/task.py merge T026
python scripts/task.py verify
python scripts/task.py list
```
