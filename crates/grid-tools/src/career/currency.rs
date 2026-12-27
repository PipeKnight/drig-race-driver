//! The currency the career shows. The database, the saves and every rule keep
//! money in pounds; the original converts only the text (`FEMoney`, 0x4DF4A0)
//! by the `currency` row of the player's nationality [V, D]
//! (docs/CAREER_RESEARCH.md, "Money on screen").

use super::data::{Error, Result, float, int, table, text};
use grid_formats::database::Database;

/// The player's nationality (`nationality.id`): american. AUTHORED: the
/// original asks for it with the profile, the port does not yet.
pub const PLAYER_NATIONALITY: i32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Currency {
    /// `currency.name_string_id`: also the guide's speech suffix.
    pub name: String,
    /// `currency.conversion_rate`: units for a stored pound.
    pub rate: f32,
    /// Language ids of the symbol, the group separator and their order.
    keys: [String; 3],
    symbol: String,
    separator: String,
    pattern: String,
}

impl Default for Currency {
    /// The dollars row.
    fn default() -> Self {
        Self::new("dollars", 2., "dollars_symbol", "comma_separator")
    }
}

/// The shipped English strings, for a language file without them.
fn english(key: &str) -> &str {
    match key {
        "pounds_symbol" => "£",
        "dollars_symbol" => "$",
        "euros_symbol" => "€",
        "yen_symbol" => "¥",
        "comma_separator" => ",",
        "dot_separator" => ".",
        "currency_value_string" => "[SYMBOL][VALUE]",
        other => other,
    }
}

impl Currency {
    fn new(name: &str, rate: f32, symbol: &str, separator: &str) -> Self {
        let [symbol, separator, pattern] = [symbol, separator, "currency_value_string"];
        Self {
            name: name.into(),
            rate,
            keys: [symbol, separator, pattern].map(str::to_owned),
            symbol: english(symbol).into(),
            separator: english(separator).into(),
            pattern: english(pattern).into(),
        }
    }

    /// The currency of a nationality: `nationality.currency_id` →
    /// `currency` (0x4D57F0) [V].
    pub fn of_nationality(db: &Database, nationality: i32) -> Result<Self> {
        let row = |name: &str, id: i32| {
            table(db, name)?
                .rows()
                .find(|r| r.int("id") == Some(id))
                .ok_or_else(|| Error(format!("database table {name} has no row {id}")))
        };
        let r = row("currency", int(&row("nationality", nationality)?, "currency_id")?)?;
        Ok(Self::new(
            &text(&r, "name_string_id")?,
            float(&r, "conversion_rate")?,
            &text(&r, "symbol_string_id")?,
            &text(&r, "separator_string_id")?,
        ))
    }

    /// Takes the symbol, the separator and their order from the player's
    /// language; `text` looks a language key up.
    pub fn localize(&mut self, text: impl Fn(&str) -> Option<String>) {
        let [symbol, separator, pattern] = &self.keys;
        for (part, key) in [(&mut self.symbol, symbol), (&mut self.separator, separator), (&mut self.pattern, pattern)] {
            if let Some(local) = text(key) {
                *part = local;
            }
        }
    }

    /// The shown amount: `(int)(stored · rate + 0.5f)` in single precision
    /// [V 0x4DF637, 0x521F8D].
    pub fn convert(&self, stored: i64) -> i64 {
        (stored as f32 * self.rate + 0.5) as i64
    }

    /// Stored money as the pages write it.
    pub fn text(&self, stored: i64) -> String {
        let shown = self.convert(stored);
        let digits = shown.unsigned_abs().to_string();
        let mut value = String::new();
        for (i, digit) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                value.push_str(&self.separator);
            }
            value.push(digit);
        }
        if shown < 0 {
            value.insert(0, '-');
        }
        self.pattern.replace("[SYMBOL]", &self.symbol).replace("[VALUE]", &value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stored and shown amounts of the original (the bank read from memory,
    /// the page's picture; 27 December 2026).
    #[test]
    fn dollars_show_twice_the_stored_pounds() {
        let c = Currency::default();
        for (stored, shown) in [
            (0, "$0"),
            (40_000, "$80,000"),
            (900_000, "$1,800,000"),
            (4_960_000, "$9,920,000"),
            (40_797_500, "$81,595,000"),
        ] {
            assert_eq!(c.text(stored), shown);
        }
        // Below zero the half and the cut towards zero lose a unit, as in the
        // original; no page shows a debt.
        assert_eq!(c.text(-617_283), "$-1,234,565");
    }

    #[test]
    fn half_a_unit_rounds_up_and_the_separator_follows_the_currency() {
        let c = Currency::new("euros", 1.5, "euros_symbol", "dot_separator");
        assert_eq!((c.convert(1), c.convert(3), c.text(1_000_000)), (2, 5, "€1.500.000".into()));
        assert_eq!(Currency::new("yen", 230., "yen_symbol", "dot_separator").text(10_000), "¥2.300.000");
    }

    #[test]
    fn the_language_gives_the_symbol_and_the_order() {
        let mut c = Currency::default();
        c.localize(|key| (key == "currency_value_string").then(|| "[VALUE] [SYMBOL]".into()));
        assert_eq!(c.text(1_000), "2,000 $");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_nationality_picks_the_shipped_row() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let db = crate::read_database(&root).unwrap();
        assert_eq!(Currency::of_nationality(&db, PLAYER_NATIONALITY).unwrap(), Currency::default());
        let shown = |nationality| Currency::of_nationality(&db, nationality).unwrap().text(1_000);
        // English, japanese (dollars, not the unused yen) and german.
        assert_eq!([shown(1), shown(3), shown(4)], ["£1,000", "$2,000", "€1.500"]);
    }
}
