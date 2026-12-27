//! GRID's unquoted comma-delimited tuning subset, retaining positional lexemes.
use crate::{Result, fail};
#[derive(Debug)]
pub struct Row<'a> {
    pub fields: Vec<&'a str>,
}
#[derive(Debug)]
pub struct Table<'a> {
    pub rows: Vec<Row<'a>>,
    pub blank_lines: usize,
}
/// Cells per row in the staging buffer of the original tokenizer 0x00991240.
pub const STAGED_CELLS: usize = 360;
impl<'a> Row<'a> {
    /// The row as the original tokenizer 0x00991240 stages it for the positional
    /// decoders: exactly 360 cells. The tokenizer clears every cell before it reads
    /// the file, so cells that a short row never reaches stay empty (decoded like any
    /// empty cell). A longer row overruns into the next row's cells, which no decoder
    /// reads in the one-row car files. The cars of the downloadable packs have 20 such
    /// cells, all empty or zero; those are dropped, any other text there is refused.
    pub fn staged(&self) -> Result<Row<'a>> {
        let mut fields = self.fields.clone();
        let empty = |f: &&str| f.is_empty() || f.parse::<f64>().is_ok_and(|v| v == 0.);
        if let Some(at) = fields.iter().skip(STAGED_CELLS).position(|f| !empty(f)) {
            return fail(STAGED_CELLS + at, "tuning row exceeds 360 staged cells");
        }
        fields.resize(STAGED_CELLS, "");
        Ok(Row { fields })
    }
    pub fn number(&self, index: usize) -> Result<Option<f64>> {
        let text = self.fields.get(index).ok_or(crate::Error {
            offset: index,
            message: "tuning column out of bounds",
        })?;
        if text.is_empty() {
            return Ok(None);
        }
        let value: f64 = text.parse().map_err(|_| crate::Error {
            offset: index,
            message: "tuning field is not numeric",
        })?;
        if !value.is_finite() {
            return fail(index, "nonfinite tuning field");
        }
        Ok(Some(value))
    }
}
pub fn read(bytes: &[u8]) -> Result<Table<'_>> {
    if bytes.len() > 4 * 1024 * 1024 {
        return fail(0, "tuning file exceeds limit");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| crate::Error {
        offset: 0,
        message: "invalid tuning UTF-8",
    })?;
    if text.bytes().any(|b| b == b'"' || b == 0) {
        return fail(0, "quoted or NUL tuning variant unsupported");
    }
    let mut out = Table {
        rows: Vec::new(),
        blank_lines: 0,
    };
    let mut count = 0;
    for line in text.lines() {
        if line.contains('\r') {
            return fail(0, "bare carriage return in tuning row");
        }
        if line.is_empty() {
            out.blank_lines += 1;
            continue;
        }
        let fields: Vec<_> = line.split(',').collect();
        count += fields.len();
        if fields.len() > 16384 || count > 1_000_000 || out.rows.len() >= 100_000 {
            return fail(0, "tuning row/field count limit");
        }
        out.rows.push(Row { fields });
    }
    if out.rows.is_empty() {
        return fail(0, "tuning table has no populated rows");
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_positional_strings_numeric_lexemes_empty_tail_and_blank_lines() {
        let t = read(b"car,Standard,1.140e3,-0.260000,\r\n\r\nroad,2,\n").unwrap();
        assert_eq!(t.blank_lines, 1);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(
            t.rows[0].fields,
            ["car", "Standard", "1.140e3", "-0.260000", ""]
        );
        assert_eq!(t.rows[0].number(2).unwrap(), Some(1140.));
        assert_eq!(t.rows[0].number(4).unwrap(), None);
        assert!(t.rows[0].number(0).is_err());
        assert!(t.rows[0].number(5).is_err());
    }
    #[test]
    fn staged_rows_pad_short_rows_drop_empty_surplus_cells_and_refuse_others() {
        let short = Row {
            fields: vec!["car", "car", "Standard"],
        };
        let staged = short.staged().unwrap();
        assert_eq!(staged.fields.len(), STAGED_CELLS);
        assert_eq!(&staged.fields[..3], ["car", "car", "Standard"]);
        assert!(staged.fields[3..].iter().all(|f| f.is_empty()));
        assert_eq!(staged.number(359).unwrap(), None);
        let mut full = vec!["1"; STAGED_CELLS];
        full.push("");
        let staged = Row { fields: full.clone() }.staged().unwrap();
        assert_eq!(staged.fields, vec!["1"; STAGED_CELLS]);
        full[STAGED_CELLS] = "2";
        assert!(Row { fields: full.clone() }.staged().is_err());
        full[STAGED_CELLS] = "";
        full.extend(["0.000000", ""]);
        assert_eq!(Row { fields: full.clone() }.staged().unwrap().fields, vec!["1"; STAGED_CELLS]);
        full.push("0.5");
        assert_eq!(Row { fields: full }.staged().unwrap_err().offset, STAGED_CELLS + 3);
    }
    #[test]
    fn rejects_unsupported_framing_and_nonfinite_numeric_requests() {
        for b in [b"".as_slice(), b"a,\"b,c\"", b"a\rb", b"a,\0", b"\xff"] {
            assert!(read(b).is_err());
        }
        let t = read(b"NaN,inf,1e999").unwrap();
        for i in 0..3 {
            assert!(t.rows[0].number(i).is_err());
        }
    }
}
