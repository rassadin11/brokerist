//! Идентификаторы эмитента, инструмента, торгового режима и внешних записей.
//!
//! Каталог хранит справочный снимок. Подтверждение юридического лица и
//! соответствие внешних ключей проверяет вызывающий код до регистрации.

use std::{collections::btree_map::Entry, collections::BTreeMap, error::Error, fmt};

use crate::{
    provenance::SourceId,
    values::{Currency, LotSize, Unit},
};

/// Ошибка проверки записи или конфликта ключей каталога.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogError {
    /// Пустой или пробельный внутренний идентификатор.
    EmptyId,
    /// Пустой или пробельный внешний ключ.
    EmptyProviderKey,
    /// Пустое или пробельное имя эмитента.
    EmptyIssuerName,
    /// Пустой или пробельный тикер.
    EmptyTicker,
    /// Для того же идентификатора эмитента уже сохранена другая запись.
    ConflictingIssuer,
    /// Для того же идентификатора инструмента уже сохранена другая запись.
    ConflictingInstrument,
    /// Для той же пары инструмента и режима уже сохранена другая запись.
    ConflictingTradingMode,
    /// Внешний ключ уже привязан к другой записи.
    ConflictingProviderKey,
    /// Указанный эмитент отсутствует в каталоге.
    UnknownIssuer,
    /// Указанный инструмент отсутствует в каталоге.
    UnknownInstrument,
    /// Указанная пара инструмента и торгового режима отсутствует в каталоге.
    UnknownTradingMode,
    /// Пропущен целый лот бумаги или задан лот в штуках для криптопары.
    InvalidLotSize,
    /// Валюта котировки спотовой пары отличается от USDT.
    InvalidQuoteCurrency,
}

impl fmt::Display for CatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::EmptyId => "пустой идентификатор",
            Self::EmptyProviderKey => "пустой внешний ключ",
            Self::EmptyIssuerName => "пустое имя эмитента",
            Self::EmptyTicker => "пустой тикер",
            Self::ConflictingIssuer => "конфликт записей эмитента",
            Self::ConflictingInstrument => "конфликт записей инструмента",
            Self::ConflictingTradingMode => "конфликт записей торгового режима",
            Self::ConflictingProviderKey => "конфликт привязок внешнего ключа",
            Self::UnknownIssuer => "эмитент отсутствует в каталоге",
            Self::UnknownInstrument => "инструмент отсутствует в каталоге",
            Self::UnknownTradingMode => "пара инструмента и режима отсутствует в каталоге",
            Self::InvalidLotSize => "размер лота несовместим с типом актива",
            Self::InvalidQuoteCurrency => "для поддерживаемых спотовых пар требуется USDT",
        })
    }
}

impl Error for CatalogError {}

macro_rules! catalog_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub struct $name(String);

        impl $name {
            /// Сохраняет идентификатор дословно. Сравнение учитывает регистр.
            ///
            /// # Errors
            ///
            /// Возвращает [`CatalogError::EmptyId`] для пустой или пробельной строки.
            pub fn new(id: impl Into<String>) -> Result<Self, CatalogError> {
                let id = id.into();
                if id.trim().is_empty() {
                    return Err(CatalogError::EmptyId);
                }
                Ok(Self(id))
            }

            /// Возвращает исходную строку идентификатора.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

catalog_id!(
    /// Внутренний идентификатор юридического лица.
    IssuerId
);
catalog_id!(
    /// Внутренний идентификатор отдельной бумаги или спотовой пары.
    InstrumentId
);
catalog_id!(
    /// Внутренний идентификатор режима, уникальный с учётом площадки.
    TradingModeId
);

/// Пара внутреннего инструмента и режима, однозначная в пределах каталога.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct TradingKey {
    pub instrument: InstrumentId,
    pub mode: TradingModeId,
}

/// Дословный внешний ключ в области источника.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ProviderKey {
    source: SourceId,
    key: String,
}

impl ProviderKey {
    /// Создаёт внешний ключ. При составном ключе его однозначное кодирование
    /// и область схемы задаёт вызывающий код.
    ///
    /// # Errors
    ///
    /// Возвращает [`CatalogError::EmptyProviderKey`] для пустой или пробельной строки.
    pub fn new(source: SourceId, key: impl Into<String>) -> Result<Self, CatalogError> {
        let key = key.into();
        if key.trim().is_empty() {
            return Err(CatalogError::EmptyProviderKey);
        }
        Ok(Self { source, key })
    }

    /// Возвращает идентификатор источника.
    pub fn source(&self) -> &SourceId {
        &self.source
    }

    /// Возвращает исходный внешний ключ без нормализации.
    pub fn as_str(&self) -> &str {
        &self.key
    }
}

/// Запись каталога, с которой однозначно сопоставлен внешний ключ.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderTarget {
    Instrument(InstrumentId),
    TradingMode(TradingKey),
}

/// Эмитент с внутренним идентификатором и отображаемым именем.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Issuer {
    pub id: IssuerId,
    pub name: String,
}

/// Степень подтверждения связи инструмента с эмитентом.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IssuerLink {
    /// Эмитент отсутствует или неизвестен.
    Unknown,
    /// Адаптер хранит предполагаемую принадлежность.
    Unconfirmed(IssuerId),
    /// Адаптер проверил юридическое лицо и передал указатель на подтверждающую запись.
    Confirmed {
        issuer: IssuerId,
        evidence: ProviderKey,
    },
}

impl IssuerLink {
    /// Возвращает идентификатор только для подтверждённой связи.
    pub fn confirmed_issuer(&self) -> Option<&IssuerId> {
        match self {
            Self::Confirmed { issuer, .. } => Some(issuer),
            Self::Unknown | Self::Unconfirmed(_) => None,
        }
    }
}

/// Базовый актив спотовой пары.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CryptoAsset {
    Btc,
    Eth,
}

/// Тип актива в каталоге.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetKind {
    Share,
    Bond,
    CryptoPair(CryptoAsset),
}

impl AssetKind {
    /// Возвращает единицу количества и знаменателя цены за единицу.
    pub fn unit(self) -> Unit {
        match self {
            Self::Share | Self::Bond => Unit::Security,
            Self::CryptoPair(CryptoAsset::Btc) => Unit::Btc,
            Self::CryptoPair(CryptoAsset::Eth) => Unit::Eth,
        }
    }
}

/// Бумага или спотовая пара. Каждый класс акции и выпуск имеют свой идентификатор.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Instrument {
    pub id: InstrumentId,
    pub kind: AssetKind,
    pub issuer: IssuerLink,
}

/// Справочные свойства инструмента в конкретном режиме.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TradingMode {
    pub key: TradingKey,
    pub ticker: String,
    /// Валюта котировки за единицу или расчётов по бумаге данного режима.
    /// Для поддерживаемых криптопар всегда [`Currency::Usdt`].
    pub currency: Currency,
    /// Для бумаги это целое положительное число штук на лот. Для криптопары — `None`.
    pub lot_size: Option<LotSize>,
}

/// Справочный каталог в памяти. Повтор идентичной записи идемпотентен.
#[derive(Debug, Default)]
pub struct Catalog {
    issuers: BTreeMap<IssuerId, Issuer>,
    instruments: BTreeMap<InstrumentId, Instrument>,
    modes: BTreeMap<TradingKey, TradingMode>,
    provider_keys: BTreeMap<ProviderKey, ProviderTarget>,
}

impl Catalog {
    /// Добавляет эмитента. Одинаковые имена допустимы у разных эмитентов.
    ///
    /// # Errors
    ///
    /// Возвращает [`CatalogError::EmptyIssuerName`] для пустого или пробельного имени
    /// и [`CatalogError::ConflictingIssuer`] при несовпадении записи того же эмитента.
    pub fn insert_issuer(&mut self, issuer: Issuer) -> Result<(), CatalogError> {
        if issuer.name.trim().is_empty() {
            return Err(CatalogError::EmptyIssuerName);
        }
        insert_unique(
            self.issuers.entry(issuer.id.clone()),
            issuer,
            CatalogError::ConflictingIssuer,
        )
    }

    /// Добавляет инструмент, сохраняя статус связи с эмитентом.
    ///
    /// # Errors
    ///
    /// Возвращает [`CatalogError::UnknownIssuer`], если указанный эмитент отсутствует,
    /// и [`CatalogError::ConflictingInstrument`] при несовпадении записи по тому же ключу.
    pub fn insert_instrument(&mut self, instrument: Instrument) -> Result<(), CatalogError> {
        match &instrument.issuer {
            IssuerLink::Unconfirmed(issuer) | IssuerLink::Confirmed { issuer, .. }
                if !self.issuers.contains_key(issuer) =>
            {
                return Err(CatalogError::UnknownIssuer);
            }
            _ => {}
        }
        insert_unique(
            self.instruments.entry(instrument.id.clone()),
            instrument,
            CatalogError::ConflictingInstrument,
        )
    }

    /// Добавляет режим зарегистрированного инструмента.
    ///
    /// # Errors
    ///
    /// Возвращает [`CatalogError::UnknownInstrument`] при отсутствии инструмента,
    /// [`CatalogError::EmptyTicker`] при пустом или пробельном тикере,
    /// [`CatalogError::InvalidLotSize`] при несовместимом размере лота,
    /// [`CatalogError::InvalidQuoteCurrency`] при валюте криптопары, отличной от USDT, и
    /// [`CatalogError::ConflictingTradingMode`] при несовпадении записи по тому же ключу.
    pub fn insert_trading_mode(&mut self, mode: TradingMode) -> Result<(), CatalogError> {
        let instrument = self
            .instrument(&mode.key.instrument)
            .ok_or(CatalogError::UnknownInstrument)?;
        if mode.ticker.trim().is_empty() {
            return Err(CatalogError::EmptyTicker);
        }
        if mode.lot_size.is_some() != (instrument.kind.unit() == Unit::Security) {
            return Err(CatalogError::InvalidLotSize);
        }
        if matches!(instrument.kind, AssetKind::CryptoPair(_)) && mode.currency != Currency::Usdt {
            return Err(CatalogError::InvalidQuoteCurrency);
        }
        insert_unique(
            self.modes.entry(mode.key.clone()),
            mode,
            CatalogError::ConflictingTradingMode,
        )
    }

    /// Регистрирует внешний ключ уже добавленного инструмента или режима.
    ///
    /// # Errors
    ///
    /// Возвращает [`CatalogError::UnknownInstrument`] или [`CatalogError::UnknownTradingMode`]
    /// при отсутствии цели и [`CatalogError::ConflictingProviderKey`] при другой привязке того же ключа.
    pub fn bind_provider_key(
        &mut self,
        key: ProviderKey,
        target: ProviderTarget,
    ) -> Result<(), CatalogError> {
        match &target {
            ProviderTarget::Instrument(id) if !self.instruments.contains_key(id) => {
                return Err(CatalogError::UnknownInstrument);
            }
            ProviderTarget::TradingMode(key) if !self.modes.contains_key(key) => {
                return Err(CatalogError::UnknownTradingMode);
            }
            _ => {}
        }
        insert_unique(
            self.provider_keys.entry(key),
            target,
            CatalogError::ConflictingProviderKey,
        )
    }

    /// Возвращает эмитента по внутреннему идентификатору, если он зарегистрирован.
    pub fn issuer(&self, id: &IssuerId) -> Option<&Issuer> {
        self.issuers.get(id)
    }

    /// Возвращает инструмент по внутреннему идентификатору, если он зарегистрирован.
    pub fn instrument(&self, id: &InstrumentId) -> Option<&Instrument> {
        self.instruments.get(id)
    }

    /// Возвращает режим зарегистрированной пары инструмента и режима.
    pub fn trading_mode(&self, key: &TradingKey) -> Option<&TradingMode> {
        self.modes.get(key)
    }

    /// Ищет точные совпадения тикера в заданном режиме с учётом регистра.
    /// Возвращает записи по возрастанию идентификатора инструмента.
    pub fn modes_by_ticker<'a>(
        &'a self,
        mode: &'a TradingModeId,
        ticker: &'a str,
    ) -> impl Iterator<Item = &'a TradingMode> {
        self.modes
            .values()
            .filter(move |row| &row.key.mode == mode && row.ticker == ticker)
    }

    /// Возвращает зарегистрированную привязку внешнего ключа.
    pub fn resolve_provider_key(&self, key: &ProviderKey) -> Option<&ProviderTarget> {
        self.provider_keys.get(key)
    }

    /// Перечисляет выпуски с подтверждённой связью с эмитентом, каждый один раз
    /// по возрастанию идентификатора инструмента. У неизвестного эмитента выдача пуста.
    pub fn bonds_for_issuer<'a>(
        &'a self,
        issuer: &'a IssuerId,
    ) -> impl Iterator<Item = &'a Instrument> {
        self.instruments.values().filter(move |instrument| {
            instrument.kind == AssetKind::Bond
                && instrument.issuer.confirmed_issuer() == Some(issuer)
        })
    }

    /// Перечисляет выпуски подтверждённого эмитента выбранного инструмента в том
    /// же порядке, что [`Self::bonds_for_issuer`]. Возвращает `None`, если инструмент
    /// отсутствует либо его связь не подтверждена.
    pub fn bonds_for_instrument(
        &self,
        id: &InstrumentId,
    ) -> Option<impl Iterator<Item = &Instrument>> {
        let issuer = self.instrument(id)?.issuer.confirmed_issuer()?;
        Some(self.bonds_for_issuer(issuer))
    }
}

fn insert_unique<K: Ord, V: Eq>(
    entry: Entry<'_, K, V>,
    value: V,
    conflict: CatalogError,
) -> Result<(), CatalogError> {
    match entry {
        Entry::Vacant(slot) => {
            slot.insert(value);
            Ok(())
        }
        Entry::Occupied(slot) if slot.get() == &value => Ok(()),
        Entry::Occupied(_) => Err(conflict),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::{Lots, ValueError};

    fn issuer_id(id: &str) -> IssuerId {
        IssuerId::new(id).unwrap()
    }

    fn instrument_id(id: &str) -> InstrumentId {
        InstrumentId::new(id).unwrap()
    }

    fn provider_key(source: &str, key: &str) -> ProviderKey {
        ProviderKey::new(SourceId::new(source).unwrap(), key).unwrap()
    }

    fn confirmed(id: &str, record: &str) -> IssuerLink {
        IssuerLink::Confirmed {
            issuer: issuer_id(id),
            evidence: provider_key("demo-registry", record),
        }
    }

    fn instrument(id: &str, kind: AssetKind, issuer: IssuerLink) -> Instrument {
        Instrument {
            id: instrument_id(id),
            kind,
            issuer,
        }
    }

    fn trading_mode(
        instrument: &str,
        mode: &str,
        ticker: &str,
        currency: Currency,
        lot_size: Option<LotSize>,
    ) -> TradingMode {
        TradingMode {
            key: TradingKey {
                instrument: instrument_id(instrument),
                mode: TradingModeId::new(mode).unwrap(),
            },
            ticker: ticker.to_owned(),
            currency,
            lot_size,
        }
    }

    #[test]
    fn resolves_share_classes_to_the_same_confirmed_bond() {
        let mut catalog = Catalog::default();
        for issuer in ["issuer-1", "issuer-2"] {
            catalog
                .insert_issuer(Issuer {
                    id: issuer_id(issuer),
                    name: "Орион".to_owned(),
                })
                .unwrap();
        }
        let common = instrument("A1", AssetKind::Share, confirmed("issuer-1", "common"));
        let preferred = instrument("A2", AssetKind::Share, confirmed("issuer-1", "preferred"));
        let bond = instrument("B1", AssetKind::Bond, confirmed("issuer-1", "issue-1"));
        let namesake = instrument("B2", AssetKind::Bond, confirmed("issuer-2", "issue-2"));
        let candidate = instrument(
            "B3",
            AssetKind::Bond,
            IssuerLink::Unconfirmed(issuer_id("issuer-1")),
        );
        for row in [&common, &preferred, &bond, &namesake, &candidate] {
            catalog.insert_instrument(row.clone()).unwrap();
        }
        catalog.insert_instrument(bond.clone()).unwrap();
        let direct = catalog.instrument(&bond.id).unwrap();

        for share in [&common, &preferred] {
            let from_share = catalog
                .bonds_for_instrument(&share.id)
                .unwrap()
                .collect::<Vec<_>>();
            assert_eq!(from_share, vec![direct]);
            assert!(std::ptr::eq(from_share[0], direct));
        }
        assert_eq!(
            catalog
                .bonds_for_issuer(&issuer_id("issuer-2"))
                .collect::<Vec<_>>(),
            vec![&namesake],
        );
        assert!(catalog.bonds_for_instrument(&candidate.id).is_none());
        assert!(catalog
            .bonds_for_instrument(&instrument_id("unknown"))
            .is_none());
    }

    #[test]
    fn distinguishes_modes_with_the_same_ticker() {
        let mut catalog = Catalog::default();
        let share = instrument("A1", AssetKind::Share, IssuerLink::Unknown);
        catalog.insert_instrument(share).unwrap();
        let main = trading_mode(
            "A1",
            "demo-main",
            "ORION",
            Currency::Rub,
            Some(LotSize::new(10).unwrap()),
        );
        let other = trading_mode(
            "A1",
            "demo-other",
            "ORION",
            Currency::Cny,
            Some(LotSize::new(5).unwrap()),
        );
        for row in [&main, &other] {
            catalog.insert_trading_mode(row.clone()).unwrap();
            assert_eq!(catalog.trading_mode(&row.key), Some(row));
            assert_eq!(
                catalog
                    .modes_by_ticker(&row.key.mode, "ORION")
                    .collect::<Vec<_>>(),
                vec![row],
            );
        }
        assert_eq!(catalog.modes_by_ticker(&main.key.mode, "orion").count(), 0);
        let quantity = main.lot_size.unwrap().quantity(Lots(17)).unwrap();
        assert_eq!(quantity.amount(), "170".parse().unwrap());
        assert_eq!(quantity.unit(), Unit::Security);
    }

    #[test]
    fn finds_both_crypto_pairs_by_provider_key() {
        let mut catalog = Catalog::default();
        for (pair, asset, unit) in [
            ("BTCUSDT", CryptoAsset::Btc, Unit::Btc),
            ("ETHUSDT", CryptoAsset::Eth, Unit::Eth),
        ] {
            let ticker = trading_mode(pair, "binance-spot", pair, Currency::Usdt, None);
            let record = instrument(pair, AssetKind::CryptoPair(asset), IssuerLink::Unknown);
            let key = provider_key("binance", pair);
            catalog.insert_instrument(record.clone()).unwrap();
            catalog.insert_trading_mode(ticker.clone()).unwrap();
            catalog
                .bind_provider_key(key.clone(), ProviderTarget::TradingMode(ticker.key.clone()))
                .unwrap();

            let Some(ProviderTarget::TradingMode(target)) = catalog.resolve_provider_key(&key)
            else {
                panic!("Криптопара отсутствует в каталоге");
            };
            assert_eq!(catalog.trading_mode(target), Some(&ticker));
            assert_eq!(catalog.instrument(&target.instrument), Some(&record));
            assert_eq!(record.kind.unit(), unit);
            assert!(catalog.bonds_for_instrument(&record.id).is_none());
        }
    }

    #[test]
    fn rejects_blank_identifiers_and_preserves_nonblank_strings() {
        let source = SourceId::new("demo").unwrap();
        for blank in ["", " \t\n", "\u{2003}"] {
            assert_eq!(IssuerId::new(blank), Err(CatalogError::EmptyId));
            assert_eq!(InstrumentId::new(blank), Err(CatalogError::EmptyId));
            assert_eq!(TradingModeId::new(blank), Err(CatalogError::EmptyId));
            assert_eq!(
                ProviderKey::new(source.clone(), blank),
                Err(CatalogError::EmptyProviderKey),
            );
        }
        let key = ProviderKey::new(source.clone(), " Key ").unwrap();
        assert_eq!(key.source(), &source);
        assert_eq!(key.as_str(), " Key ");
        assert_ne!(key, provider_key("demo", "key"));
        assert_ne!(instrument_id(" A1 "), instrument_id("A1"));
        assert_eq!(LotSize::new(0), Err(ValueError::ZeroLotSize));
    }

    #[test]
    fn refuses_conflicting_provider_binding_without_modifying_the_catalog() {
        let mut catalog = Catalog::default();
        let share = instrument("A1", AssetKind::Share, IssuerLink::Unknown);
        let mode = trading_mode(
            "A1",
            "demo-main",
            "ORION",
            Currency::Rub,
            Some(LotSize::new(10).unwrap()),
        );
        catalog.insert_instrument(share.clone()).unwrap();
        catalog.insert_trading_mode(mode.clone()).unwrap();
        let key = provider_key("demo", "key");
        let instrument_target = ProviderTarget::Instrument(share.id);
        let mode_target = ProviderTarget::TradingMode(mode.key);
        for _ in 0..2 {
            catalog
                .bind_provider_key(key.clone(), instrument_target.clone())
                .unwrap();
        }
        assert_eq!(
            catalog.bind_provider_key(key.clone(), mode_target.clone()),
            Err(CatalogError::ConflictingProviderKey),
        );
        let other_source = provider_key("other", "key");
        catalog
            .bind_provider_key(other_source.clone(), mode_target.clone())
            .unwrap();
        assert_eq!(catalog.resolve_provider_key(&key), Some(&instrument_target));
        assert_eq!(
            catalog.resolve_provider_key(&other_source),
            Some(&mode_target)
        );
    }

    #[test]
    fn rejects_dangling_links_empty_fields_and_incompatible_lots() {
        let mut catalog = Catalog::default();
        let share = instrument("A1", AssetKind::Share, confirmed("issuer-1", "common"));
        let mode = trading_mode("A1", "demo-main", "", Currency::Rub, None);
        let key = provider_key("demo", "missing");
        assert_eq!(
            catalog.insert_instrument(share.clone()),
            Err(CatalogError::UnknownIssuer)
        );
        assert_eq!(
            catalog.insert_trading_mode(mode.clone()),
            Err(CatalogError::UnknownInstrument)
        );
        assert_eq!(
            catalog.bind_provider_key(key.clone(), ProviderTarget::Instrument(share.id.clone())),
            Err(CatalogError::UnknownInstrument),
        );
        assert_eq!(
            catalog.bind_provider_key(key.clone(), ProviderTarget::TradingMode(mode.key.clone())),
            Err(CatalogError::UnknownTradingMode),
        );
        assert!(catalog.resolve_provider_key(&key).is_none());

        let mut issuer = Issuer {
            id: issuer_id("issuer-1"),
            name: " ".to_owned(),
        };
        assert_eq!(
            catalog.insert_issuer(issuer.clone()),
            Err(CatalogError::EmptyIssuerName)
        );
        issuer.name = "Орион".to_owned();
        catalog.insert_issuer(issuer).unwrap();
        catalog.insert_instrument(share).unwrap();

        assert_eq!(
            catalog.insert_trading_mode(mode.clone()),
            Err(CatalogError::EmptyTicker)
        );
        let mut mode = mode;
        mode.ticker = "ORION".to_owned();
        assert_eq!(
            catalog.insert_trading_mode(mode),
            Err(CatalogError::InvalidLotSize)
        );

        let crypto = instrument(
            "BTCUSDT",
            AssetKind::CryptoPair(CryptoAsset::Btc),
            IssuerLink::Unknown,
        );
        let invalid_lot = trading_mode(
            "BTCUSDT",
            "binance-spot",
            "BTCUSDT",
            Currency::Usdt,
            Some(LotSize::new(1).unwrap()),
        );
        catalog.insert_instrument(crypto).unwrap();
        assert_eq!(
            catalog.insert_trading_mode(invalid_lot.clone()),
            Err(CatalogError::InvalidLotSize)
        );
        let wrong_currency = TradingMode {
            currency: Currency::Usd,
            lot_size: None,
            ..invalid_lot
        };
        assert_eq!(
            catalog.insert_trading_mode(wrong_currency),
            Err(CatalogError::InvalidQuoteCurrency)
        );
    }

    #[test]
    fn repeated_payloads_are_idempotent_and_conflicts_preserve_originals() {
        let mut catalog = Catalog::default();
        let issuer = Issuer {
            id: issuer_id("issuer-1"),
            name: "Орион".to_owned(),
        };
        let share = instrument("A1", AssetKind::Share, confirmed("issuer-1", "common"));
        let mode = trading_mode(
            "A1",
            "demo-main",
            "ORION",
            Currency::Rub,
            Some(LotSize::new(10).unwrap()),
        );
        for _ in 0..2 {
            catalog.insert_issuer(issuer.clone()).unwrap();
            catalog.insert_instrument(share.clone()).unwrap();
            catalog.insert_trading_mode(mode.clone()).unwrap();
        }
        assert_eq!(
            catalog.insert_issuer(Issuer {
                name: "Другое имя".to_owned(),
                ..issuer.clone()
            }),
            Err(CatalogError::ConflictingIssuer),
        );
        assert_eq!(
            catalog.insert_instrument(Instrument {
                kind: AssetKind::Bond,
                ..share.clone()
            }),
            Err(CatalogError::ConflictingInstrument),
        );
        assert_eq!(
            catalog.insert_trading_mode(TradingMode {
                currency: Currency::Usd,
                ..mode.clone()
            }),
            Err(CatalogError::ConflictingTradingMode),
        );
        assert_eq!(catalog.issuer(&issuer.id), Some(&issuer));
        assert_eq!(catalog.instrument(&share.id), Some(&share));
        assert_eq!(catalog.trading_mode(&mode.key), Some(&mode));
    }
}
