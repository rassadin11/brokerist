# Каталог инструментов и торговых режимов

Модуль [`brokerist_domain::instruments`](../crates/domain/src/instruments.rs) хранит справочный снимок в памяти. Каждому классу акции, выпуску облигации и спотовой паре соответствует отдельный `InstrumentId`. Две акции одной компании имеют один `IssuerId` и разные `InstrumentId`. Пара `TradingKey { instrument, mode }` хранит принадлежность инструмента к режиму. `TradingModeId` включает область площадки и подходит для нескольких инструментов. В T013 событие и отбор дивидендов используют `InstrumentId` выбранного класса акции. `IssuerId` помогает найти выпуски того же юридического лица. Дополнительные сессии по [решению 004](decisions/004-market-history.md) описываются отдельно от режима.

## Пример

У обыкновенной акции A1 и привилегированной A2 подтверждена связь с одним юридическим лицом. В список связанных выпусков попадает B1. У одноимённого эмитента другой идентификатор, поэтому его B2 доступен напрямую, а переход от A1 или A2 его исключает. Сведения и ключи в примере синтетические.

```rust
use brokerist_domain::instruments::{
    AssetKind, Catalog, CatalogError, CryptoAsset, Instrument, InstrumentId, Issuer, IssuerId,
    IssuerLink, ProviderKey, ProviderTarget, TradingKey, TradingMode, TradingModeId,
};
use brokerist_domain::provenance::SourceId;
use brokerist_domain::values::{Currency, LotSize, Lots};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut catalog = Catalog::default();
    let company = IssuerId::new("issuer-1")?;
    let namesake = IssuerId::new("issuer-2")?;
    for id in [&company, &namesake] {
        catalog.insert_issuer(Issuer { id: id.clone(), name: "Орион".to_owned() })?;
    }

    let registry = SourceId::new("demo-registry")?;
    for (id, kind, issuer) in [
        ("A1", AssetKind::Share, &company),
        ("A2", AssetKind::Share, &company),
        ("B1", AssetKind::Bond, &company),
        ("B2", AssetKind::Bond, &namesake),
    ] {
        catalog.insert_instrument(Instrument {
            id: InstrumentId::new(id)?,
            kind,
            issuer: IssuerLink::Confirmed {
                issuer: issuer.clone(),
                evidence: ProviderKey::new(registry.clone(), format!("record/{id}"))?,
            },
        })?;
    }
    catalog.insert_instrument(Instrument {
        id: InstrumentId::new("B3")?,
        kind: AssetKind::Bond,
        issuer: IssuerLink::Unconfirmed(company.clone()),
    })?;

    let b1_id = InstrumentId::new("B1")?;
    let b1 = catalog.instrument(&b1_id).unwrap();
    for share in ["A1", "A2"] {
        let linked: Vec<_> = catalog.bonds_for_instrument(&InstrumentId::new(share)?)
            .unwrap()
            .collect();
        assert_eq!(linked, vec![b1]);
    }
    assert!(catalog.instrument(&InstrumentId::new("B2")?).is_some());
    assert!(catalog.bonds_for_instrument(&InstrumentId::new("B3")?).is_none());

    let source = SourceId::new("demo-exchange")?;
    for (mode, currency, lot) in [("demo/main", Currency::Rub, 10), ("demo/other", Currency::Cny, 5)] {
        let key = TradingKey {
            instrument: InstrumentId::new("A1")?,
            mode: TradingModeId::new(mode)?,
        };
        let lot_size = LotSize::new(lot)?;
        catalog.insert_trading_mode(TradingMode {
            key: key.clone(),
            ticker: "ORION".to_owned(),
            currency,
            lot_size: Some(lot_size),
        })?;
        let external = ProviderKey::new(source.clone(), format!("{mode}/ORION"))?;
        let target = ProviderTarget::TradingMode(key.clone());
        catalog.bind_provider_key(external.clone(), target.clone())?;
        assert_eq!(catalog.resolve_provider_key(&external), Some(&target));
        let row = catalog.modes_by_ticker(&key.mode, "ORION").next().unwrap();
        assert_eq!(row.currency, currency);
        assert_eq!(row.lot_size.unwrap().quantity(Lots(17))?.amount(), (17 * lot).to_string().parse()?);
    }
    let spot = SourceId::new("demo-spot")?;
    for (symbol, base) in [("BTCUSDT", CryptoAsset::Btc), ("ETHUSDT", CryptoAsset::Eth)] {
        let id = InstrumentId::new(symbol)?;
        let mode = TradingModeId::new("demo-spot/spot")?;
        let key = TradingKey { instrument: id.clone(), mode: mode.clone() };
        catalog.insert_instrument(Instrument {
            id, kind: AssetKind::CryptoPair(base), issuer: IssuerLink::Unknown,
        })?;
        catalog.insert_trading_mode(TradingMode {
            key: key.clone(), ticker: symbol.to_owned(), currency: Currency::Usdt, lot_size: None,
        })?;
        let external = ProviderKey::new(spot.clone(), symbol)?;
        let target = ProviderTarget::TradingMode(key);
        catalog.bind_provider_key(external.clone(), target.clone())?;
        assert_eq!(catalog.resolve_provider_key(&external), Some(&target));
        assert_eq!(catalog.modes_by_ticker(&mode, symbol).count(), 1);
        assert_eq!(
            catalog.bind_provider_key(external, ProviderTarget::Instrument(b1_id.clone())),
            Err(CatalogError::ConflictingProviderKey),
        );
    }
    assert_eq!(ProviderKey::new(spot, " "), Err(CatalogError::EmptyProviderKey));
    Ok(())
}
```

## Записи, единицы и ключи

| Тип | Публичный API и смысл |
| --- | --- |
| `IssuerId`, `InstrumentId`, `TradingModeId` | `new(str)` проверяет внутренний идентификатор, `as_str()` возвращает исходную строку. Сравнение учитывает регистр. |
| `Issuer { id, name }` | Юридическое лицо. Одинаковые отображаемые названия допустимы у разных эмитентов. |
| `Instrument { id, kind, issuer }` | `AssetKind::Share`, `Bond` или `CryptoPair(CryptoAsset::Btc)` / `CryptoPair(CryptoAsset::Eth)`. `kind.unit()` возвращает `Unit::Security`, `Unit::Btc` либо `Unit::Eth` из [контракта величин](values.md). |
| `IssuerLink` | `Unknown` при неизвестном или отсутствующем эмитенте, `Unconfirmed(id)` при возможной связи, `Confirmed { issuer, evidence }` после проверки юридического лица. `confirmed_issuer()` возвращает идентификатор лишь в последнем случае. |
| `TradingMode { key, ticker, currency, lot_size }` | Тикер в режиме, валюта котировки или расчётов по бумаге, положительный целый `LotSize` в штуках за лот для акций и облигаций. Для спотовой пары `lot_size = None`, поскольку объём выражается в базовом активе и допускает дроби. |
| `ProviderKey::new(source, key)` | Дословный внешний ключ в области [`SourceId`](provenance.md). `source()` и `as_str()` дают составляющие. |
| `ProviderTarget` | `Instrument(id)` для записи всей бумаги или пары, `TradingMode(key)` для записи отдельного режима. |

Для MOEX ISS адаптер хранит ключ режима с площадкой, рынком, `BOARDID` и `SECID`. Для Т‑Инвестиций передаёт UID, FIGI или пару из тикера и `class_code` с указанием схемы ключа и с учётом проверенного соответствия. Для Binance Spot достаточно ключей `BTCUSDT` и `ETHUSDT` в области этого источника и режима. По [требованиям продукта](product.md#криптовалюта) каталог поддерживает спотовые BTC/USDT и ETH/USDT. Базовый актив задаёт `CryptoAsset`, а `Catalog::insert_trading_mode` требует `Currency::Usdt` для каждой из этих пар. Адаптер подтверждает спотовый рынок и состав пары по данным площадки. T009 сверяет валюту цены свечи и единицу базового объёма с записью режима и инструмента. Форму ключей, однозначное кодирование компонентов и сопоставление между источниками задаёт адаптер. [Рынок РФ](sources/market/README.md), [спотовые пары](sources/crypto/README.md).

Адаптер передаёт `Confirmed` после проверки идентичности юридического лица по устойчивому ключу в области источника или по официальному документу. Между источниками сведения сверяют по юрисдикции и ИНН, ОГРН или другому подтверждённому реестровому идентификатору. Поле `evidence` содержит указатель на подтверждающую запись. Для него достаточно создать `ProviderKey`, регистрация через `bind_provider_key` относится к отдельным привязкам инструментов и режимов. Название и бренд служат для отображения и поиска. [Исследование связей выпусков](sources/bonds/README.md), [решение 003](decisions/003-data.md).

Валюта режима применима к котировке в деньгах или расчётам по бумаге. Для процентной цены облигации сохраняют единицу `NominalPercent`, валюту номинала, валюту расчётов и дату расчётов по контракту выпуска. Размер лота соответствует снимку режима. Для исторических сделок адаптеру нужен действовавший на дату лот. Десятичный шаг количества криптопары принадлежит правилам площадки. [Точные величины](values.md), [данные по облигациям](sources/bonds/README.md).

## Операции и ошибки

- `Catalog::default()` создаёт пустой каталог. Сначала добавь эмитентов через `insert_issuer`, затем инструменты через `insert_instrument` и режимы через `insert_trading_mode`. Для известного кандидата и подтверждённой связи запись эмитента должна существовать.
- `issuer(id)`, `instrument(id)` и `trading_mode(key)` возвращают ссылку на найденную запись либо `None`.
- `modes_by_ticker(mode, ticker)` возвращает все дословные совпадения в режиме по возрастанию `InstrumentId`. Несколько совпадений требуют выбора по идентификатору. Порядок совпадений лексикографический, с учётом регистра.
- `bind_provider_key(key, target)` связывает ключ с существующей записью, `resolve_provider_key(key)` возвращает цель или `None`. Для одного ключа доступна одна цель, источники образуют независимые области.
- `bonds_for_issuer(id)` возвращает подтверждённые выпуски по возрастанию `InstrumentId`. Каждый выпуск встречается один раз, даже при нескольких режимах торгов. `bonds_for_instrument(id)` возвращает ту же выдачу по подтверждённому эмитенту выбранного инструмента. `None` означает отсутствующий инструмент или отсутствие подтверждённой связи. Пустая выдача при известном эмитенте означает отсутствие связанных выпусков в снимке.
- Повтор идентичной записи или привязки успешен. Конфликт возвращает ошибку, сохраняя исходную запись. Для новой редакции справочника вызывающий код собирает новый снимок с проверенными изменениями.

| Ошибка | Причина |
| --- | --- |
| `EmptyId`, `EmptyProviderKey` | Внутренний идентификатор или внешний ключ пуст либо содержит только пробельные символы. |
| `EmptyIssuerName`, `EmptyTicker` | Имя эмитента или тикер пусты либо содержат только пробельные символы. |
| `UnknownIssuer`, `UnknownInstrument`, `UnknownTradingMode` | Ссылка указывает на незарегистрированную запись. |
| `InvalidLotSize` | У бумаги пропущен размер лота либо криптопаре присвоен размер лота в штуках. `LotSize::new(0)` возвращает `ValueError::ZeroLotSize`. |
| `InvalidQuoteCurrency` | Валюта спотовой пары отличается от USDT. |
| `ConflictingIssuer`, `ConflictingInstrument`, `ConflictingTradingMode` | Запись с таким ключом уже есть и содержит другие данные. |
| `ConflictingProviderKey` | Ключ уже указывает на другую цель. |

Поиск по идентификаторам и привязкам использует упорядоченные карты. Поиск по тикеру или эмитенту обходит записи соответствующей карты и отдаёт результаты лениво. Объём памяти растёт пропорционально числу записей, привязок и длине строк.
