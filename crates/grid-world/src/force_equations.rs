//! Bounded sparse equation lifecycle used by the selected vehicle force solver.
//!
//! Vehicle row production, active limits and event advancement remain separate.
//! Selection requires closed groups: every row term must name a selected variable.
use crate::Error;

pub const CAPACITY: usize = 40;
pub const MAX_TERMS: usize = 8;
pub const SNAPSHOT_WORDS: usize = 884;

/// Where the layout keeps its variables (value, then the fixed and solved
/// bytes), its rows and the physical row of each logical one.
const VARIABLES: usize = 4;
const ROWS: usize = 84;
const ROW: usize = 19;
const MAPPING: usize = 844;
/// Inside a row: the count, the coefficients, their variables, the right
/// side and the selected byte.
const COEFFICIENTS: usize = 1;
const TERMS: usize = 9;
const RHS: usize = 17;
const SELECTED: usize = 18;

/// The equations live in the bounded reference layout itself: a solve
/// allocates nothing, and the vehicle step keeps the words as its solver
/// storage.
#[derive(Clone, Debug)]
pub struct System {
    words: [u32; SNAPSHOT_WORDS],
}

impl System {
    pub fn new(variables: usize) -> Result<Self, Error> {
        if variables > CAPACITY {
            return Err(Error("too many force variables"));
        }
        let mut words = [0; SNAPSHOT_WORDS];
        words[2] = variables as u32;
        Ok(Self { words })
    }

    /// Start a vehicle solve over retained storage. Entry counts may be stale;
    /// only the three counters and low solver-mode byte are reset.
    pub fn reset_storage(mut storage: [u32; SNAPSHOT_WORDS]) -> Self {
        storage[0] = 0;
        storage[1] = (storage[1] & !255) | 1;
        storage[2] = 0;
        storage[3] = 0;
        Self { words: storage }
    }

    fn variables(&self) -> usize {
        self.words[2] as usize
    }

    fn rows(&self) -> usize {
        self.words[3] as usize
    }

    /// The word of a variable's value; the fixed and solved bytes follow it.
    fn variable(&self, id: usize) -> Result<usize, Error> {
        if id >= self.variables() {
            return Err(Error("invalid force variable"));
        }
        Ok(VARIABLES + id * 2)
    }

    fn fixed(&self, id: usize) -> bool {
        self.words[VARIABLES + id * 2 + 1] & 0xff != 0
    }

    fn solved(&self, id: usize) -> bool {
        self.words[VARIABLES + id * 2 + 1] & 0xff00 != 0
    }

    fn row(&self, physical: usize) -> &[u32; ROW] {
        self.words[ROWS + physical * ROW..][..ROW].try_into().expect("a row")
    }

    fn row_mut(&mut self, physical: usize) -> &mut [u32; ROW] {
        (&mut self.words[ROWS + physical * ROW..][..ROW]).try_into().expect("a row")
    }

    pub fn allocate_variable(&mut self) -> Result<usize, Error> {
        let id = self.variables();
        if id == CAPACITY {
            return Err(Error("too many force variables"));
        }
        self.words[VARIABLES + id * 2] = 0;
        self.words[VARIABLES + id * 2 + 1] &= 0xffff0000;
        self.words[2] += 1;
        Ok(id)
    }

    pub fn logical_count(&self) -> usize {
        self.words[0] as usize
    }

    pub fn is_fixed(&self, id: usize) -> Result<bool, Error> {
        self.variable(id).map(|_| self.fixed(id))
    }

    pub fn unfix(&mut self, id: usize) -> Result<(), Error> {
        let at = self.variable(id)?;
        self.words[at + 1] &= !0xff;
        Ok(())
    }

    pub fn set_value(&mut self, id: usize, value: f32) -> Result<(), Error> {
        if !value.is_finite() {
            return Err(Error("nonfinite force value"));
        }
        let at = self.variable(id)?;
        self.words[at] = value.to_bits();
        Ok(())
    }

    /// Remove by logical identity, move the last physical row and retain its tail.
    pub fn remove(&mut self, logical: usize) -> Result<(), Error> {
        if logical >= self.logical_count() {
            return Err(Error("invalid logical force row"));
        }
        let physical = self.words[MAPPING + logical] as usize;
        if physical >= self.rows() {
            return Err(Error("removed force row"));
        }
        let last = self.rows() - 1;
        for id in &mut self.words[MAPPING..] {
            if *id == physical as u32 {
                *id = u32::MAX;
            }
            if *id == last as u32 {
                *id = physical as u32;
            }
        }
        *self.row_mut(physical) = *self.row(last);
        self.words[3] -= 1;
        Ok(())
    }

    /// Append in input order; fixed terms reduce RHS even if their coefficient is zero.
    pub fn add(&mut self, terms: &[(usize, f32)], rhs: f32) -> Result<(), Error> {
        let (physical, logical) = (self.rows(), self.logical_count());
        if physical == CAPACITY
            || logical == CAPACITY
            || terms.len() > MAX_TERMS
            || !rhs.is_finite()
            || terms
                .iter()
                .any(|(id, c)| *id >= self.variables() || !c.is_finite())
        {
            return Err(Error("invalid force equation"));
        }
        // The terms behind the count keep what an earlier row left there.
        let (mut count, mut rhs) = (0, rhs);
        for &(id, coefficient) in terms {
            if self.fixed(id) {
                rhs -= f32::from_bits(self.words[VARIABLES + id * 2]) * coefficient;
            } else if coefficient != 0. {
                let row = self.row_mut(physical);
                row[COEFFICIENTS + count] = coefficient.to_bits();
                row[TERMS + count] = id as u32;
                count += 1;
            }
        }
        let row = self.row_mut(physical);
        row[0] = count as u32;
        row[RHS] = rhs.to_bits();
        row[SELECTED] &= !255;
        self.words[MAPPING + logical] = physical as u32;
        self.words[0] += 1;
        self.words[3] += 1;
        Ok(())
    }

    /// Substitute the first occurrence in each row; swap-last removal retains tail storage.
    pub fn fix(&mut self, id: usize, value: f32) -> Result<(), Error> {
        if id >= self.variables() || !value.is_finite() {
            return Err(Error("invalid fixed force variable"));
        }
        for physical in 0..self.rows() {
            let row = self.row_mut(physical);
            let count = row[0] as usize;
            if let Some(index) = row[TERMS..][..count].iter().position(|v| *v == id as u32) {
                let coefficient = f32::from_bits(row[COEFFICIENTS + index]);
                row[RHS] = (f32::from_bits(row[RHS]) - coefficient * value).to_bits();
                row[COEFFICIENTS + index] = row[COEFFICIENTS + count - 1];
                row[TERMS + index] = row[TERMS + count - 1];
                row[0] -= 1;
            }
        }
        let at = VARIABLES + id * 2;
        self.words[at] = value.to_bits();
        self.words[at + 1] = (self.words[at + 1] & !0xff) | 1;
        Ok(())
    }

    /// Solve a nonempty square closed group. Failure still marks its selected rows.
    pub fn select(&mut self, rows: &[usize], variables: &[usize]) -> Result<bool, Error> {
        if rows.iter().any(|&id| id >= self.logical_count()) {
            return Err(Error("invalid logical force row"));
        }
        if rows.len() > CAPACITY {
            return Err(Error("invalid or unclosed force selection"));
        }
        let mut physical = [0; CAPACITY];
        for (slot, &id) in physical.iter_mut().zip(rows) {
            *slot = self.words[MAPPING + id] as usize;
        }
        self.select_physical(&physical[..rows.len()], variables)
    }

    fn select_physical(&mut self, rows: &[usize], variables: &[usize]) -> Result<bool, Error> {
        self.validate_selection(rows, variables)?;
        let n = variables.len();
        // The wheels' groups have at most three unknowns.
        let (mut small, mut large) = ([0.; 16], Vec::new());
        let matrix = if n <= 4 {
            &mut small[..n * n]
        } else {
            large.resize(n * n, 0.);
            &mut large[..]
        };
        let mut rhs = [0.; CAPACITY];
        for (i, &id) in rows.iter().enumerate() {
            let row = self.row_mut(id);
            for j in 0..row[0] as usize {
                let column = variables
                    .iter()
                    .position(|v| *v == row[TERMS + j] as usize)
                    .expect("closed group");
                // The original assigns, rather than sums, duplicate variable terms.
                matrix[i * n + column] = f32::from_bits(row[COEFFICIENTS + j]);
            }
            rhs[i] = f32::from_bits(row[RHS]);
            row[SELECTED] = (row[SELECTED] & !255) | 1;
        }
        let mut values = [0.; CAPACITY];
        if !eliminate(matrix, &mut rhs[..n], &mut values[..n]) {
            return Ok(false);
        }
        for (&id, value) in variables.iter().zip(values) {
            let at = VARIABLES + id * 2;
            self.words[at] = value.to_bits();
            self.words[at + 1] = (self.words[at + 1] & !0xff00) | 0x100;
        }
        Ok(true)
    }

    fn validate_selection(&self, rows: &[usize], variables: &[usize]) -> Result<(), Error> {
        if variables.is_empty()
            || variables.len() > CAPACITY
            || rows.len() != variables.len()
            || rows.iter().any(|id| *id >= self.rows())
            || variables.iter().any(|id| *id >= self.variables())
            || variables
                .iter()
                .enumerate()
                .any(|(i, id)| variables[..i].contains(id))
            || rows
                .iter()
                .enumerate()
                .any(|(i, id)| rows[..i].contains(id))
            || rows.iter().any(|&id| {
                let row = self.row(id);
                row[TERMS..][..row[0] as usize]
                    .iter()
                    .any(|&id| !variables.contains(&(id as usize)))
            })
        {
            return Err(Error("invalid or unclosed force selection"));
        }
        Ok(())
    }

    /// Select the first N remaining rows for N unknowns, then clear temporary marks.
    /// An unsafe underdetermined/unclosed boundary is rejected before mutation.
    pub fn remaining(&mut self) -> Result<bool, Error> {
        let (mut variables, mut unknowns) = ([0; CAPACITY], 0);
        for id in (0..self.variables()).filter(|&id| !self.fixed(id) && !self.solved(id)) {
            variables[unknowns] = id;
            unknowns += 1;
        }
        let (mut rows, mut found) = ([0; CAPACITY], 0);
        for id in (0..self.rows())
            .filter(|&id| self.row(id)[SELECTED] & 255 == 0 && self.row(id)[0] != 0)
            .take(unknowns)
        {
            rows[found] = id;
            found += 1;
        }
        let success = if unknowns == 0 {
            true
        } else {
            self.select_physical(&rows[..found], &variables[..unknowns])?
        };
        for id in 0..self.rows() {
            self.row_mut(id)[SELECTED] &= !255;
        }
        for id in 0..self.variables() {
            self.words[VARIABLES + id * 2 + 1] &= !0xff00;
        }
        Ok(success)
    }

    pub fn value(&self, id: usize) -> Option<f32> {
        self.variable(id).ok().map(|at| f32::from_bits(self.words[at]))
    }

    /// Canonical bounded reference layout, including inactive slots and stale row tails.
    pub fn snapshot(&self) -> [u32; SNAPSHOT_WORDS] {
        self.words
    }
}

/// Solves for `values`; false at a zero pivot before the last column.
#[allow(clippy::assign_op_pattern)] // Preserve the observed SSE operand order.
fn eliminate(matrix: &mut [f32], rhs: &mut [f32], values: &mut [f32]) -> bool {
    let n = rhs.len();
    let mut norms = [0.; CAPACITY];
    for (norm, row) in norms.iter_mut().zip(matrix.chunks(n)) {
        *norm = row.iter().fold(0., |sum, v| v * v + sum);
    }
    for column in 0..n - 1 {
        let mut pivot = column;
        for row in column + 1..n {
            let best = matrix[pivot * n + column];
            let candidate = matrix[row * n + column];
            if best * (best / norms[pivot]) < (candidate / norms[row]) * candidate {
                pivot = row;
            }
        }
        if pivot != column {
            for j in 0..n {
                matrix.swap(column * n + j, pivot * n + j);
            }
            rhs.swap(column, pivot);
            norms.swap(column, pivot);
        }
        if matrix[column * n + column] == 0. {
            return false;
        }
        for row in column + 1..n {
            let factor = (-1. / matrix[column * n + column]) * matrix[row * n + column];
            let mut norm = 0.;
            for j in column..n {
                let value = matrix[column * n + j] * factor + matrix[row * n + j];
                matrix[row * n + j] = value;
                norm = value * value + norm;
            }
            norms[row] = norm;
            rhs[row] = factor * rhs[column] + rhs[row];
        }
    }
    for row in (0..n).rev() {
        let mut value = rhs[row];
        for j in row + 1..n {
            value -= values[j] * matrix[row * n + j];
        }
        // Deliberately retain the original unchecked last pivot division.
        values[row] = value / matrix[row * n + row];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_storage_and_logical_rows_survive_compaction() {
        let mut raw = [0x12345678; SNAPSHOT_WORDS];
        raw[0] = u32::MAX;
        raw[1] = 0xaabbccdd;
        raw[2] = u32::MAX;
        raw[3] = u32::MAX;
        let mut system = System::reset_storage(raw);
        let id = system.allocate_variable().unwrap();
        system.add(&[(id, 2.)], 4.).unwrap();
        system.add(&[(id, 3.)], 9.).unwrap();
        system.add(&[(id, 4.)], 16.).unwrap();
        system.remove(0).unwrap();
        assert!(system.select(&[0], &[id]).is_err());
        assert!(system.select(&[2], &[id]).unwrap());
        assert_eq!(system.value(id), Some(4.));
        assert_eq!(system.snapshot()[1], 0xaabbcc01);
        assert_eq!(system.snapshot()[5] & 0xffff0000, 0x12340000);
        assert_eq!(system.snapshot()[844], u32::MAX);
        assert_eq!(system.snapshot()[846], 0);
        system.add(&[(id, 5.)], 25.).unwrap();
        assert_eq!(system.logical_count(), 4);
        assert!(system.select(&[3], &[id]).unwrap());
        assert_eq!(system.value(id), Some(5.));
    }

    #[test]
    fn fixes_then_solves_and_clears_marks() {
        let mut system = System::new(3).unwrap();
        system.add(&[(0, 2.), (1, 3.), (2, 1.)], 12.).unwrap();
        system.add(&[(1, 2.), (2, -1.)], 3.).unwrap();
        system.fix(0, 2.).unwrap();
        assert!(system.remaining().unwrap());
        assert_eq!(system.value(1), Some(2.2));
        assert_eq!(system.value(2), Some(1.4));
        assert_eq!(system.snapshot()[5], 1);
        assert_eq!(system.snapshot()[7], 0);
        assert_eq!(system.snapshot()[84 + 18], 0);
    }

    #[test]
    fn rejects_unclosed_group_before_marking() {
        let mut system = System::new(2).unwrap();
        system.add(&[(0, 1.), (1, 2.)], 3.).unwrap();
        let before = system.snapshot();
        assert!(system.select(&[0], &[0]).is_err());
        assert_eq!(system.snapshot(), before);
    }

    #[test]
    fn zero_elimination_pivot_fails_but_last_pivot_is_unchecked() {
        let mut system = System::new(2).unwrap();
        system.add(&[(1, 1.)], 2.).unwrap();
        system.add(&[(1, 2.)], 3.).unwrap();
        assert!(!system.remaining().unwrap());
        assert_eq!(system.value(1), Some(0.));
        let mut system = System::new(1).unwrap();
        system.add(&[], 1.).unwrap();
        assert!(system.select(&[0], &[0]).unwrap());
        assert_eq!(system.value(0), Some(f32::INFINITY));
    }
}
