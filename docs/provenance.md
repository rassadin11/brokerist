# Даты, время и происхождение наблюдения

Публичный модуль [`brokerist_domain::provenance`](../crates/domain/src/provenance.rs) задаёт календарные даты, моменты и сведения о происхождении данных по [решению 003](decisions/003-data.md). Единицы и валюту несёт тип значения, например `Money` или `Quantity` из [`values`](values.md).

## Пример

Синтетическое наблюдение относится к торговой дате 1 января 2025 года. Событие произошло в 00:30 по времени со смещением +03:00, то есть 31 декабря 2024 года в 21:30 UTC. Точная публикация и получение произошли позднее. Второй пример сохраняет публикацию, для которой известна только дата.

```rust
use brokerist_domain::provenance::{
    Date, Moment, ObservationValue, Provenance, ProvenanceError, PublicationTime, SourceId,
};
use brokerist_domain::values::{Currency, Decimal, Money};

fn main() -> Result<(), ProvenanceError> {
    let trade_date: Date = "2025-01-01".parse()?;
    let utc_date: Date = "2024-12-31".parse()?;
    let event = Moment::new(trade_date, 0, 30, 0, 0, 180)?;
    let utc_event = Moment::new(utc_date, 21, 30, 0, 0, 0)?;
    let published = Moment::new(trade_date, 0, 31, 0, 0, 180)?;
    let received = Moment::new(trade_date, 0, 35, 0, 0, 180)?;
    let provenance = Provenance {
        source: SourceId::new("demo-venue")?,
        source_reference: Some("example-001".to_owned()),
        trading_date: Some(trade_date),
        event_at: Some(event),
        published_at: Some(PublicationTime::Moment(published)),
        received_at: received,
    };

    assert_eq!(event, utc_event);
    assert_eq!(event.unix_timestamp(), (1_735_680_600, 0));
    assert_eq!(event.offset_minutes(), 180);
    assert_eq!(event.local_date(), trade_date);
    assert_eq!(utc_event.local_date(), utc_date);
    assert_eq!(provenance.trading_date, Some(trade_date));
    assert!(event < published && published < provenance.received_at);

    let date_only = PublicationTime::Date("2025-02-13".parse()?);
    assert_ne!(provenance.published_at, Some(date_only));

    let zero = Money { amount: Decimal::ZERO, currency: Currency::Rub };
    let confirmed_zero = ObservationValue::Confirmed(zero);
    let unknown = ObservationValue::Unknown;
    let scenario_zero = ObservationValue::Scenario(zero);
    assert_ne!(confirmed_zero, unknown);
    assert_ne!(confirmed_zero, scenario_zero);
    Ok(())
}
```

## Календарная дата и момент

- `Date::new(year, month, day)` проверяет дату в григорианском календаре от 0001-01-01 до 9999-12-31 включительно. `components()` возвращает год, месяц и день от 1. Разбор принимает ровно `YYYY-MM-DD` с цифрами ASCII, вывод использует ту же форму. Сравнение идёт по календарю.
- `Moment::new(date, hour, minute, second, nanosecond, offset_minutes)` принимает местную дату, часы 0–23, минуты и секунды 0–59, наносекунды 0–999 999 999 и смещение от −1439 до 1439 минут. Местное время равно UTC плюс смещение. Местный год и год в UTC лежат в пределах 1–9999. Високосные секунды и часовые пояса с правилами перехода находятся за пределами модели. Известное смещение для нужной даты передаёт вызывающий код.
- `Moment::from_unix_timestamp(seconds, nanosecond)` создаёт момент UTC с нулевым смещением. `unix_timestamp()` возвращает пару из целых секунд Unix, округлённых вниз, и наносекунд внутри секунды. Перед эпохой `(-1, 500_000_000)` означает 1969-12-31 23:59:59,5 UTC. Для метки в миллисекундах Unix передай `millis.div_euclid(1000)` и `millis.rem_euclid(1000) as u32 * 1_000_000`. Преобразование точное.
- `Moment` сравнивается и хешируется по секундам и наносекундам UTC. `local_date()`, `local_time()` и `offset_minutes()` сохраняют доступ к представлению с исходным смещением. `local_time()` возвращает часы, минуты, секунды и наносекунды по порядку. Для различения исходных представлений одного момента сохраняй метку поставщика или сравнивай её смещение отдельно.

## Источник, временные поля и состояние значения

| Тип или поле | Смысл |
| --- | --- |
| `SourceId::new(id)`, `id.as_str()` | Проверенная непустая строка источника. Строки сравниваются с учётом регистра, без нормализации. |
| `Provenance::source_reference` | Ссылка, ключ или указатель на исходную запись, если доступен. |
| `Provenance::trading_date` | Дата сессии из календаря торгового режима. Границы сессии и правила присвоения даты принадлежат рыночному модулю. |
| `Provenance::event_at` | Момент события, если известны время и смещение. |
| `Provenance::received_at` | Известный момент получения данных. Его передаёт вызывающий код. |
| `Provenance::published_at` | `Some(PublicationTime::Date(date))` при точности до дня, `Some(PublicationTime::Moment(moment))` при известном моменте или `None` при отсутствии сведений. Порядок публикаций с разной точностью определяет модуль отбора редакций. |
| `ObservationValue<T>` | `Confirmed(T)` для известного значения, включая явный ноль. `Unknown` для пропуска. `Scenario(T)` для сценария или оценки. |

Временные поля заполняются независимо. Например, известный график может быть получен раньше события. У моментальной метки без подтверждённого смещения адаптер сохраняет исходную строку, а `event_at` оставляет пустым. Для публикации, которую источник датирует только днём, сохраняй `PublicationTime::Date`. Границы отчётного периода, его стандарт и редакцию задаёт модуль отчётности. Значение `None` во временном поле и `ObservationValue::Unknown` в показателе описывают разные пропуски.

## Ошибки

| `ProvenanceError` | Причина |
| --- | --- |
| `InvalidDate` | Недопустимая дата или нарушение формы YYYY-MM-DD. |
| `InvalidTime` | Компонент времени суток или наносекунды выходят за допустимый диапазон. |
| `InvalidOffset` | Смещение выходит за диапазон от −23:59 до +23:59. |
| `MomentOutOfRange` | Нормализация в UTC даёт год вне диапазона 1–9999. |
| `EmptySourceId` | Строка пуста или состоит из пробельных символов. |
