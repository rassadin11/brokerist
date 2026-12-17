//! Точные величины без неявного округления. Суммы знаковые, цены и объёмы неотрицательны.
//!
//! ```
//! use brokerist_domain::values::{Currency, Money, NominalPercent, Unit, ValueError};
//!
//! let nominal = Money { amount: "1000".parse()?, currency: Currency::Rub };
//! let price = NominalPercent::new("97.25".parse()?)?.price(nominal)?;
//! assert_eq!(price.unit(), Unit::Security);
//! assert_eq!(price.money().amount, "972.50".parse()?);
//! # Ok::<(), ValueError>(())
//! ```

use ethnum::I256;
use std::{fmt, num::NonZeroU64, str::FromStr};

/// Причина отказа в создании величины или выполнении операции.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueError {
    InvalidDecimal,
    PrecisionLoss,
    Overflow,
    DivisionByZero,
    CurrencyMismatch,
    UnitMismatch,
    NegativeValue,
    ZeroLotSize,
    IncompleteLot,
}

impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidDecimal => "неверная запись десятичного числа",
            Self::PrecisionLoss => "точность не поддерживается",
            Self::Overflow => "значение вне допустимого диапазона",
            Self::DivisionByZero => "деление на ноль",
            Self::CurrencyMismatch => "валюты различаются",
            Self::UnitMismatch => "несовместимые единицы количества или цены",
            Self::NegativeValue => "отрицательное значение недопустимо",
            Self::ZeroLotSize => "размер лота должен быть положительным",
            Self::IncompleteLot => "число бумаг не кратно размеру лота",
        })
    }
}

impl std::error::Error for ValueError {}

/// Способ получить результат деления в десятичной системе.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rounding {
    /// Ошибка при остатке после 18-го знака.
    Exact,
    /// До ближайшего значения с 0–18 знаками после точки, на середине от нуля.
    HalfAwayFromZero(u32),
}

const SCALE: i128 = 1_000_000_000_000_000_000;

/// Знаковое число с шагом 10⁻¹⁸ и коэффициентом `i128`.
/// Разбор по форме `-?[0-9]+(\.[0-9]{1,18})?`. Лишние знаки дают
/// [`ValueError::PrecisionLoss`], выход за диапазон — [`ValueError::Overflow`].
/// Вывод точный, без лишних нулей дробной части.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Decimal(i128);

impl FromStr for Decimal {
    type Err = ValueError;

    fn from_str(input: &str) -> Result<Self, ValueError> {
        let digits = input.strip_prefix('-').unwrap_or(input);
        let (whole, fraction) = match digits.split_once('.') {
            Some((_, "")) => return Err(ValueError::InvalidDecimal),
            Some(parts) => parts,
            None => (digits, ""),
        };
        if whole.is_empty()
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return Err(ValueError::InvalidDecimal);
        }
        if fraction.len() > 18 {
            return Err(ValueError::PrecisionLoss);
        }
        // Накопление со знаком позволяет разобрать и i128::MIN.
        let sign = if input.starts_with('-') { -1 } else { 1 };
        let mut raw = 0i128;
        for digit in whole.bytes().chain(fraction.bytes()) {
            raw = raw
                .checked_mul(10)
                .and_then(|v| v.checked_add(sign * i128::from(digit - b'0')))
                .ok_or(ValueError::Overflow)?;
        }
        raw.checked_mul(10i128.pow(18 - fraction.len() as u32))
            .map(Self)
            .ok_or(ValueError::Overflow)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let magnitude = self.0.unsigned_abs();
        let whole = magnitude / SCALE as u128;
        let fraction = magnitude % SCALE as u128;
        if self.0 < 0 {
            f.write_str("-")?;
        }
        write!(f, "{whole}")?;
        if fraction != 0 {
            write!(f, ".{}", format!("{fraction:018}").trim_end_matches('0'))?;
        }
        Ok(())
    }
}

impl Decimal {
    /// Точный ноль.
    pub const ZERO: Self = Self(0);

    /// Сумма в той же шкале или ошибка переполнения.
    pub fn checked_add(self, rhs: Self) -> Result<Self, ValueError> {
        self.0
            .checked_add(rhs.0)
            .map(Self)
            .ok_or(ValueError::Overflow)
    }

    /// Разность `self − rhs` в той же шкале или ошибка переполнения.
    pub fn checked_sub(self, rhs: Self) -> Result<Self, ValueError> {
        self.0
            .checked_sub(rhs.0)
            .map(Self)
            .ok_or(ValueError::Overflow)
    }

    /// Точное произведение. Ошибка при переполнении или потере точности.
    pub fn checked_mul(self, rhs: Self) -> Result<Self, ValueError> {
        Self::ratio(I256::from(self.0) * rhs.0, SCALE, Rounding::Exact)
    }

    /// Частное `self / divisor`. Ошибка при делении на ноль, переполнении
    /// или неподдерживаемой точности согласно [`Rounding`].
    pub fn checked_div(self, divisor: Self, rounding: Rounding) -> Result<Self, ValueError> {
        Self::ratio(I256::from(self.0) * SCALE, divisor.0, rounding)
    }

    /// Округление до указанного числа знаков после точки, на середине от нуля.
    /// Ошибка при переполнении или запросе более 18 знаков.
    pub fn round(self, places: u32) -> Result<Self, ValueError> {
        Self::ratio(self.0.into(), 1, Rounding::HalfAwayFromZero(places))
    }

    // Числитель уже выражен в шагах 10⁻¹⁸. Произведение двух i128 помещается
    // в I256. При округлении увеличиваем знаменатель, чтобы делить один раз.
    fn ratio(numerator: I256, denominator: i128, rounding: Rounding) -> Result<Self, ValueError> {
        if denominator == 0 {
            return Err(ValueError::DivisionByZero);
        }
        let step = match rounding {
            Rounding::Exact => 1,
            Rounding::HalfAwayFromZero(places @ 0..=18) => 10i128.pow(18 - places),
            _ => return Err(ValueError::PrecisionLoss),
        };
        let denominator = I256::from(denominator) * step;
        let mut quotient = numerator / denominator;
        let remainder = numerator % denominator;
        if remainder != 0 && rounding == Rounding::Exact {
            return Err(ValueError::PrecisionLoss);
        }
        if remainder.abs() * 2 >= denominator.abs() {
            quotient += numerator.signum() * denominator.signum();
        }
        i128::try_from(quotient * step)
            .map(Self)
            .map_err(|_| ValueError::Overflow)
    }

    fn nonnegative(self) -> Result<(), ValueError> {
        if self < Self::ZERO {
            return Err(ValueError::NegativeValue);
        }
        Ok(())
    }
}

/// Валюта суммы или котировки. Конвертации и валюты по умолчанию нет.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Currency {
    Rub,
    Usd,
    Eur,
    Cny,
    Usdt,
}

/// Сумма в единицах валюты. Может быть отрицательной, например при убытке.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Money {
    pub amount: Decimal,
    pub currency: Currency,
}

impl Money {
    fn same_currency(self, rhs: Self) -> Result<(), ValueError> {
        if self.currency != rhs.currency {
            return Err(ValueError::CurrencyMismatch);
        }
        Ok(())
    }

    /// Сумма без округления. Ошибка при разных валютах или переполнении.
    pub fn checked_add(self, rhs: Self) -> Result<Self, ValueError> {
        self.same_currency(rhs)?;
        Ok(Self {
            amount: self.amount.checked_add(rhs.amount)?,
            ..self
        })
    }

    /// Разность `self − rhs`. Ошибка при разных валютах или переполнении.
    pub fn checked_sub(self, rhs: Self) -> Result<Self, ValueError> {
        self.same_currency(rhs)?;
        Ok(Self {
            amount: self.amount.checked_sub(rhs.amount)?,
            ..self
        })
    }

    /// Точное умножение на безразмерный коэффициент.
    /// Ошибка при переполнении или потере точности.
    pub fn checked_mul(self, factor: Decimal) -> Result<Self, ValueError> {
        Ok(Self {
            amount: self.amount.checked_mul(factor)?,
            ..self
        })
    }

    /// Изменение в процентах `(self − base) × 100 / base`. Округление
    /// применяется один раз к процентам. Ошибка при разных валютах,
    /// неположительной базе, переполнении или неподдерживаемой точности.
    pub fn change_percent(self, base: Self, rounding: Rounding) -> Result<Decimal, ValueError> {
        self.same_currency(base)?;
        base.amount.nonnegative()?;
        let difference = I256::from(self.amount.0) - base.amount.0;
        Decimal::ratio(difference * (100 * SCALE), base.amount.0, rounding)
    }

    /// Максимальное целое число лотов бумаг в пределах суммы до учёта комиссии.
    /// Остаток не тратится. Ошибка при отрицательной сумме, нулевой цене,
    /// другой валюте, неверной единице или числе приобретаемых бумаг сверх `u64`.
    pub fn whole_lots(self, price: UnitPrice, size: LotSize) -> Result<Lots, ValueError> {
        self.same_currency(price.money)?;
        self.amount.nonnegative()?;
        if price.unit != Unit::Security {
            return Err(ValueError::UnitMismatch);
        }
        if price.money.amount == Decimal::ZERO {
            return Err(ValueError::DivisionByZero);
        }
        let securities = self.amount.0 / price.money.amount.0;
        let size = i128::from(size.get());
        let count =
            u64::try_from(securities - securities % size).map_err(|_| ValueError::Overflow)?;
        Ok(Lots(count / size as u64))
    }
}

/// Единица количества или знаменатель цены. Лоты учитываются через [`Lots`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unit {
    Security,
    Btc,
    Eth,
}

/// Неотрицательный объём базового актива или целое число бумаг.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Quantity {
    amount: Decimal,
    unit: Unit,
}

impl Quantity {
    /// Количество в указанной единице. Отклоняет отрицательные значения,
    /// для бумаг также дробные значения и числа сверх `u64`.
    pub fn new(amount: Decimal, unit: Unit) -> Result<Self, ValueError> {
        amount.nonnegative()?;
        if unit == Unit::Security {
            if amount.0 % SCALE != 0 {
                return Err(ValueError::PrecisionLoss);
            }
            u64::try_from(amount.0 / SCALE).map_err(|_| ValueError::Overflow)?;
        }
        Ok(Self { amount, unit })
    }

    /// Объём без округления в единицах [`Self::unit`].
    pub fn amount(self) -> Decimal {
        self.amount
    }

    /// Бумаги в штуках либо базовый актив пары.
    pub fn unit(self) -> Unit {
        self.unit
    }

    /// Сумма объёмов. Ошибка при разных единицах или переполнении.
    /// Принадлежность одному инструменту проверяет вызывающий код.
    pub fn checked_add(self, rhs: Self) -> Result<Self, ValueError> {
        if self.unit != rhs.unit {
            return Err(ValueError::UnitMismatch);
        }
        Self::new(self.amount.checked_add(rhs.amount)?, self.unit)
    }

    /// Точное число лотов. Ошибка для криптоактива или при неполном лоте.
    pub fn to_lots(self, size: LotSize) -> Result<Lots, ValueError> {
        if self.unit != Unit::Security {
            return Err(ValueError::UnitMismatch);
        }
        let count = (self.amount.0 / SCALE) as u64; // диапазон проверен в new
        if !count.is_multiple_of(size.get()) {
            return Err(ValueError::IncompleteLot);
        }
        Ok(Lots(count / size.get()))
    }
}

/// Целое число лотов, включая ноль.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lots(pub u64);

/// Число бумаг в одном лоте данного режима на дату наблюдения.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LotSize(NonZeroU64);

impl LotSize {
    /// Размер лота в штуках. Ноль отклоняется.
    pub fn new(securities: u64) -> Result<Self, ValueError> {
        NonZeroU64::new(securities)
            .map(Self)
            .ok_or(ValueError::ZeroLotSize)
    }

    /// Число бумаг за один лот.
    pub fn get(self) -> u64 {
        self.0.get()
    }

    /// Объём целых лотов в штуках. Ошибка при выходе за диапазон `u64`.
    pub fn quantity(self, lots: Lots) -> Result<Quantity, ValueError> {
        let count = lots.0.checked_mul(self.get()).ok_or(ValueError::Overflow)?;
        Quantity::new(Decimal(i128::from(count) * SCALE), Unit::Security)
    }
}

/// Цена в валюте за одну бумагу, BTC или ETH.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitPrice {
    money: Money,
    unit: Unit,
}

impl UnitPrice {
    /// Цена за одну единицу. Отрицательная сумма отклоняется.
    pub fn new(money: Money, unit: Unit) -> Result<Self, ValueError> {
        money.amount.nonnegative()?;
        Ok(Self { money, unit })
    }

    /// Сумма за единицу, без округления.
    pub fn money(self) -> Money {
        self.money
    }

    /// Единица, за которую указана цена.
    pub fn unit(self) -> Unit {
        self.unit
    }

    /// Стоимость количества по одной цене, без комиссии.
    /// Ошибка при разных единицах, переполнении или потере точности.
    pub fn cost(self, quantity: Quantity) -> Result<Money, ValueError> {
        if quantity.unit != self.unit {
            return Err(ValueError::UnitMismatch);
        }
        self.money.checked_mul(quantity.amount)
    }
}

/// Котировка облигации в процентах текущего номинала. 100 означает весь номинал.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct NominalPercent(Decimal);

impl NominalPercent {
    /// Проценты могут превышать 100. Отрицательная котировка отклоняется.
    pub fn new(percent: Decimal) -> Result<Self, ValueError> {
        percent.nonnegative()?;
        Ok(Self(percent))
    }

    /// Число процентов без округления.
    pub fn percent(self) -> Decimal {
        self.0
    }

    /// Чистая цена за бумагу в валюте текущего номинала без НКД.
    /// Ошибка при отрицательном номинале, переполнении или потере точности.
    pub fn price(self, current_nominal: Money) -> Result<UnitPrice, ValueError> {
        current_nominal.amount.nonnegative()?;
        let amount = Decimal::ratio(
            I256::from(current_nominal.amount.0) * self.percent().0,
            100 * SCALE,
            Rounding::Exact,
        )?;
        UnitPrice::new(
            Money {
                amount,
                ..current_nominal
            },
            Unit::Security,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Rounding::{Exact, HalfAwayFromZero};
    use Unit::{Btc, Eth, Security};
    use ValueError::*;

    fn d(value: &str) -> Decimal {
        value.parse().unwrap()
    }

    fn rub(value: &str) -> Money {
        Money {
            amount: d(value),
            currency: Currency::Rub,
        }
    }

    fn usdt(value: &str) -> Money {
        Money {
            amount: d(value),
            currency: Currency::Usdt,
        }
    }

    fn price(value: &str) -> UnitPrice {
        UnitPrice::new(rub(value), Security).unwrap()
    }

    #[test]
    fn exact_decimal_inputs_and_outputs() {
        assert_eq!(rub("0.1").checked_add(rub("0.2")), Ok(rub("0.3")));
        assert_eq!(
            d("0.000000001").checked_mul(d("0.000000001")),
            Ok(d("0.000000000000000001"))
        );
        assert_eq!(d("-0.000").to_string(), "0");
        assert_eq!(d("-000.0100").to_string(), "-0.01");
        for input in [
            "", "-", " 1", "1 ", "+1", "1e2", ".1", "0.", "1.2.3", "1,2", "NaN", "９",
        ] {
            assert_eq!(input.parse::<Decimal>(), Err(InvalidDecimal), "{input}");
        }
        assert_eq!(
            "1.0000000000000000000".parse::<Decimal>(),
            Err(PrecisionLoss)
        );
    }

    #[test]
    fn boundaries_and_wide_intermediates() {
        let max = d("170141183460469231731.687303715884105727");
        let min = d("-170141183460469231731.687303715884105728");
        let step = d("0.000000000000000001");
        for value in [min, max] {
            assert_eq!(d(&value.to_string()), value);
            assert_eq!(value.checked_mul(d("1")), Ok(value));
            assert_eq!(value.checked_div(value, Exact), Ok(d("1")));
            assert_eq!(value.checked_mul(d("2")), Err(Overflow));
            assert_eq!(value.round(0), Err(Overflow));
        }
        assert_eq!(
            "170141183460469231731.687303715884105728".parse::<Decimal>(),
            Err(Overflow)
        );
        assert_eq!(
            "-170141183460469231731.687303715884105729".parse::<Decimal>(),
            Err(Overflow)
        );
        assert_eq!(max.checked_add(step), Err(Overflow));
        assert_eq!(min.checked_sub(step), Err(Overflow));
        assert_eq!(min.checked_div(d("-1"), Exact), Err(Overflow));
        assert_eq!(step.checked_mul(d("0.1")), Err(PrecisionLoss));
        assert_eq!(step.checked_div(d("2"), Exact), Err(PrecisionLoss));
        assert_eq!(step.checked_div(d("2"), HalfAwayFromZero(18)), Ok(step));
    }

    #[test]
    fn division_and_rounding_are_explicit() {
        assert_eq!(d("1").checked_div(d("0"), Exact), Err(DivisionByZero));
        assert_eq!(d("1").checked_div(d("3"), Exact), Err(PrecisionLoss));
        assert_eq!(d("1").checked_div(d("-8"), Exact), Ok(d("-0.125")));
        assert_eq!(
            d("1").checked_div(d("-8"), HalfAwayFromZero(2)),
            Ok(d("-0.13"))
        );
        assert_eq!(
            d("-2").checked_div(d("-3"), HalfAwayFromZero(2)),
            Ok(d("0.67"))
        );
        assert_eq!(d("0.005").round(2), Ok(d("0.01")));
        assert_eq!(d("-0.005").round(2), Ok(d("-0.01")));
        assert_eq!(d("-0.004999999999999999").round(2), Ok(Decimal::ZERO));
        assert_eq!(d("1").round(19), Err(PrecisionLoss));
    }

    #[test]
    fn loss_is_valid_only_as_signed_amount() {
        let loss = rub("8").checked_sub(rub("10")).unwrap();
        assert_eq!(loss, rub("-2"));
        assert_eq!(UnitPrice::new(loss, Security), Err(NegativeValue));
        assert_eq!(NominalPercent::new(loss.amount), Err(NegativeValue));
        assert_eq!(Quantity::new(loss.amount, Eth), Err(NegativeValue));
        assert_eq!(loss.checked_add(usdt("2")), Err(CurrencyMismatch));
        assert_eq!(loss.checked_sub(usdt("2")), Err(CurrencyMismatch));
    }

    #[test]
    fn relative_change_rounds_only_final_percent() {
        assert_eq!(rub("8").change_percent(rub("10"), Exact), Ok(d("-20")));
        assert_eq!(rub("150").change_percent(rub("100"), Exact), Ok(d("50")));
        assert_eq!(rub("4").change_percent(rub("3"), Exact), Err(PrecisionLoss));
        assert_eq!(
            rub("4").change_percent(rub("3"), HalfAwayFromZero(2)),
            Ok(d("33.33"))
        );
        assert_eq!(
            rub("1").change_percent(rub("0"), Exact),
            Err(DivisionByZero)
        );
        assert_eq!(
            rub("1").change_percent(rub("-1"), Exact),
            Err(NegativeValue)
        );
        assert_eq!(
            rub("1").change_percent(usdt("1"), Exact),
            Err(CurrencyMismatch)
        );
        assert_eq!(
            rub("-100000000000000000000").change_percent(rub("100000000000000000000"), Exact),
            Ok(d("-200"))
        );
    }

    #[test]
    fn bond_percent_is_distinct_from_price_per_security() {
        let quote = NominalPercent::new(d("97.25")).unwrap();
        assert_eq!(quote.percent(), price("97.25").money().amount);
        assert_eq!(quote.price(rub("1000")), Ok(price("972.50")));
        assert_eq!(quote.price(rub("800")), Ok(price("778")));
        assert_eq!(quote.price(rub("-1")), Err(NegativeValue));
        assert_eq!(quote.price(rub("0.000000000000000001")), Err(PrecisionLoss));
        let premium = NominalPercent::new(d("105")).unwrap();
        assert_eq!(
            premium.price(rub("100000000000000000000")),
            Ok(price("105000000000000000000"))
        );
    }

    #[test]
    fn spot_volumes_and_turnover() {
        let satoshi = Quantity::new(d("0.00000001"), Btc).unwrap();
        let btc = Quantity::new(d("0.125"), Btc)
            .unwrap()
            .checked_add(satoshi)
            .unwrap();
        let eth = Quantity::new(d("0.40000000"), Eth).unwrap();
        assert_eq!(btc.amount(), d("0.12500001"));
        assert_eq!(btc.unit(), Btc);
        let trade = UnitPrice::new(usdt("122.00"), Btc).unwrap();
        assert_eq!(trade.cost(btc), Ok(usdt("15.25000122")));
        assert_eq!(trade.cost(eth), Err(UnitMismatch));
        assert_eq!(btc.checked_add(eth), Err(UnitMismatch));
        assert_eq!(eth.to_lots(LotSize::new(1).unwrap()), Err(UnitMismatch));
        assert_eq!(Quantity::new(d("0.1"), Security), Err(PrecisionLoss));
    }

    #[test]
    fn lot_conversion_and_turnover() {
        assert_eq!(LotSize::new(0), Err(ZeroLotSize));
        let size = LotSize::new(10).unwrap();
        assert_eq!(size.quantity(Lots(0)).unwrap().amount(), Decimal::ZERO);
        assert_eq!(size.quantity(Lots(17)).unwrap().amount(), d("170"));
        assert_eq!(size.quantity(Lots(u64::MAX)), Err(Overflow));
        let odd = Quantity::new(d("15"), Security).unwrap();
        assert_eq!(odd.to_lots(size), Err(IncompleteLot));
        assert_eq!(odd.to_lots(LotSize::new(5).unwrap()), Ok(Lots(3)));
        let a = size.quantity(Lots(2)).unwrap();
        let b = size.quantity(Lots(3)).unwrap();
        assert_eq!(a.checked_add(b).unwrap().amount(), d("50"));
        assert_eq!(
            price("100")
                .cost(a)
                .unwrap()
                .checked_add(price("101").cost(b).unwrap()),
            Ok(rub("5030"))
        );
    }

    #[test]
    fn affordable_lots_are_floored_without_rounding_the_budget() {
        let size = LotSize::new(3).unwrap();
        let lots = rub("9980").whole_lots(price("980"), size).unwrap();
        assert_eq!(lots, Lots(3));
        assert_eq!(
            price("980").cost(size.quantity(lots).unwrap()),
            Ok(rub("8820"))
        );
        assert_eq!(
            rub("2939.999999999999999999").whole_lots(price("980"), size),
            Ok(Lots(0))
        );
        assert_eq!(rub("2940").whole_lots(price("980"), size), Ok(Lots(1)));
        assert_eq!(rub("-1").whole_lots(price("1"), size), Err(NegativeValue));
        assert_eq!(rub("1").whole_lots(price("0"), size), Err(DivisionByZero));
        assert_eq!(
            usdt("1").whole_lots(price("1"), size),
            Err(CurrencyMismatch)
        );
        let btc = UnitPrice::new(usdt("1"), Btc).unwrap();
        assert_eq!(usdt("1").whole_lots(btc, size), Err(UnitMismatch));
        assert_eq!(
            rub("100").whole_lots(price("0.000000000000000001"), size),
            Err(Overflow)
        );
    }
}
