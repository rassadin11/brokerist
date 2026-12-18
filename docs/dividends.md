# Дивиденды по классам акций

Модуль [`brokerist_domain::dividends`](../crates/domain/src/dividends.rs) хранит сообщения в памяти и выдаёт события по `InstrumentId` класса акции и `SourceId`. Связь с эмитентом и торговыми режимами определяет [каталог инструментов](instruments.md). Для A1 и A2 одного эмитента выборки независимы.

## События и единицы

| Поле `DividendEvent` | Смысл |
| --- | --- |
| `instrument` | Идентификатор класса акции. Один ISIN или класс может иметь несколько сообщений за период. |
| `message_id`, `revision` | Устойчивый ключ исходного сообщения и номер его редакции в области класса и источника. Сравнение ключей строковое с учётом регистра. Больший номер редакции означает более новую версию. |
| `decision_id` | Указатель на соответствующее решение, когда он известен. Одна ссылка на решение может встречаться у двух классов и у нескольких сообщений. |
| `amount_per_share` | `Money` в единицах указанной валюты на одну акцию. `Decimal` поддерживает точность до 18 знаков после точки. Ноль допустим. Сумма сохраняется без округления и конвертации. |
| `record_date`, `payment_date`, `payment_deadline` | Независимые календарные даты в форме `Date` с точностью до дня. `None` означает неизвестную дату. `payment_date` имеет смысл даты исполнения для `Paid` и даты, указанной поставщиком, для `ReportedByProvider`. Дата раскрытия и время получения хранятся отдельно в `Provenance`. |
| `provenance` | Источник, момент получения, исходный указатель, временные метки и дата или момент публикации по [контракту происхождения](provenance.md). |

| `DividendStage` | Какой факт подтверждает сообщение |
| --- | --- |
| `Recommended` | Рекомендация совета директоров. |
| `Approved` | Решение об объявленных дивидендах. |
| `Paid { coverage }` | Первичное сообщение об исполнении по этому классу. `coverage` сохраняет известный охват, например выплаты номинальным держателям, и допускает `None` при неизвестном охвате. |
| `ReportedByProvider` | Поставщик указал дату или факт выплаты. Требуется сверка с первичным раскрытием. |
| `Cancelled` | Сообщение об отмене. |

Тип актива проверяется по каталогу. Привязку публикации к классу акции, соответствие стадии первичному документу, смысл календарных дат и охват исполнения определяет адаптер. [Исследование источников](sources/reports/README.md#дивиденды-по-выпуску-и-стадии).

## Добавление и выборка

- `DividendHistory::default()` создаёт пустую историю. `insert(&catalog, event)` регистрирует редакцию сообщения. Для повторной загрузки того же сообщения передай тот же ключ и номер редакции. Идентичное содержимое с другим `received_at` оставляет одну запись с первым временем получения. Остальные поля участвуют в проверке совпадения. `ConflictingRevision` сохраняет прежнюю запись и сигнализирует о расхождении.
- `events_for(&instrument, &source)` возвращает новейшую редакцию каждого сообщения в лексикографическом порядке ключей. `revisions_for(&instrument, &source, message_id)` позволяет получить все редакции одного сообщения по возрастанию номера. Результат пуст для отсутствующих записей.
- `payments_for(&instrument, &source)` оставляет только `Paid` из текущих редакций в том же порядке. Известная выплата может быть частичной. Две отдельные публикации об исполнении могут описывать одно решение и пересекающийся охват. Для денежного итога по решению нужна их сверка. Совпадение суммы, дат и класса само по себе сохраняет независимость записей. Запрос относится к одному источнику. [Решение о качестве данных](decisions/003-data.md).
- Ошибки вставки `UnknownInstrument`, `NotShare`, `NegativeAmount`, `EmptyMessageId` означают соответственно отсутствующий инструмент, инструмент другого типа, отрицательную сумму либо пустой или пробельный ключ. При ошибке история остаётся прежней.

## Автономный пример для T020 и T023

Один эмитент имеет два класса акций A1 и A2 и выпуск B1. В примере A1 даёт 3 ₽ на акцию, A2 даёт 5 ₽, повтор сообщения о выплате A1 сохраняет 3 ₽. Подбор облигаций использует тот же `InstrumentId`. Стадия и известные даты из `events_for` подходят для строк истории в интерфейсе.

```rust
use brokerist_domain::dividends::{DividendError, DividendEvent, DividendHistory, DividendStage};
use brokerist_domain::instruments::{AssetKind, Catalog, Instrument, InstrumentId, Issuer, IssuerId, IssuerLink, ProviderKey};
use brokerist_domain::provenance::{Moment, Provenance};
use brokerist_domain::values::{Currency, Money};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut catalog = Catalog::default();
    let issuer = IssuerId::new("demo-issuer")?;
    let source = brokerist_domain::provenance::SourceId::new("demo-disclosure")?;
    catalog.insert_issuer(Issuer { id: issuer.clone(), name: "Орион".to_owned() })?;
    for (id, kind) in [
        ("A1", AssetKind::Share),
        ("A2", AssetKind::Share),
        ("B1", AssetKind::Bond),
    ] {
        catalog.insert_instrument(Instrument {
            id: InstrumentId::new(id)?,
            kind,
            issuer: IssuerLink::Confirmed {
                issuer: issuer.clone(),
                evidence: ProviderKey::new(source.clone(), id)?,
            },
        })?;
    }

    let a1 = InstrumentId::new("A1")?;
    let a2 = InstrumentId::new("A2")?;
    let b1 = InstrumentId::new("B1")?;
    let common = DividendEvent {
        instrument: a1.clone(),
        message_id: "paid".to_owned(),
        revision: 1,
        decision_id: Some("demo-decision".to_owned()),
        stage: DividendStage::Paid { coverage: Some("номинальные держатели".to_owned()) },
        amount_per_share: Money { amount: "3.00".parse()?, currency: Currency::Rub },
        record_date: Some("2025-06-10".parse()?),
        payment_date: Some("2025-06-18".parse()?),
        payment_deadline: Some("2025-06-30".parse()?),
        provenance: Provenance {
            source: source.clone(),
            source_reference: Some("https://example.invalid/demo-paid".to_owned()),
            trading_date: None,
            event_at: None,
            received_at: Moment::from_unix_timestamp(1_751_155_200, 0)?,
            published_at: None,
        },
    };

    let mut history = DividendHistory::default();
    history.insert(&catalog, common.clone())?;
    let mut repeated = common.clone();
    repeated.provenance.received_at = Moment::from_unix_timestamp(1_751_155_201, 0)?;
    history.insert(&catalog, repeated)?;

    let mut preferred = common.clone();
    preferred.instrument = a2.clone();
    preferred.amount_per_share.amount = "5.00".parse()?;
    history.insert(&catalog, preferred)?;
    for (key, stage) in [
        ("recommended", DividendStage::Recommended),
        ("approved", DividendStage::Approved),
    ] {
        history.insert(&catalog, DividendEvent {
            message_id: key.to_owned(),
            stage,
            payment_date: None,
            ..common.clone()
        })?;
    }
    for (id, expected, message_count) in [(&a1, "3", 3), (&a2, "5", 1)] {
        let paid: Vec<_> = history.payments_for(id, &source).collect();
        assert_eq!(paid.len(), 1);
        assert_eq!(paid[0].amount_per_share.amount, expected.parse()?);
        assert_eq!(paid[0].amount_per_share.currency, Currency::Rub);
        assert_eq!(history.events_for(id, &source).count(), message_count);
        assert_eq!(
            catalog.bonds_for_instrument(id).unwrap().collect::<Vec<_>>(),
            vec![catalog.instrument(&b1).unwrap()],
        );
        println!("{}: {} RUB на акцию, связанных выпусков: 1", id.as_str(), paid[0].amount_per_share.amount);
    }

    let mut negative = common.clone();
    negative.amount_per_share.amount = "-1".parse()?;
    assert_eq!(history.insert(&catalog, negative), Err(DividendError::NegativeAmount));
    assert_eq!(
        history.insert(&catalog, DividendEvent { instrument: b1, ..common }),
        Err(DividendError::NotShare),
    );
    Ok(())
}
```
