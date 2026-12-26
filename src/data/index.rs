//! Hash index over a static table, built at compile time.

/// Finds the rows of a table by name, without the string comparisons of a binary search.
/// `N` is a power of two, at least twice the number of rows.
pub struct NameIndex<const N: usize> {
    /// Row numbers plus one, or 0 in empty slots.
    /// Collisions go to the next slot.
    slots: [u16; N],
}

impl<const N: usize> NameIndex<N> {
    pub const fn new<T>(table: &[(&str, T)]) -> Self {
        assert!(N.is_power_of_two() && table.len() * 2 <= N && table.len() < u16::MAX as usize);
        let mut slots = [0; N];
        let mut i = 0;
        while i < table.len() {
            let mut slot = hash(table[i].0) % N;
            while slots[slot] != 0 {
                slot = (slot + 1) % N;
            }
            i += 1;
            slots[slot] = i as u16;
        }
        NameIndex { slots }
    }

    /// `table` must be the one that the index was built from.
    pub fn find<'t, T>(&self, table: &'t [(&str, T)], name: &str) -> Option<&'t T> {
        let mut slot = hash(name) % N;
        loop {
            let i = usize::from(self.slots[slot]).checked_sub(1)?;
            if table[i].0 == name {
                return Some(&table[i].1);
            }
            slot = (slot + 1) % N;
        }
    }
}

/// FNV-1a, which is fast on short names.
const fn hash(name: &str) -> usize {
    let bytes = name.as_bytes();
    let mut hash: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < bytes.len() {
        hash = (hash ^ bytes[i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    // The high bits are the best ones.
    (hash ^ (hash >> 15)) as usize
}
