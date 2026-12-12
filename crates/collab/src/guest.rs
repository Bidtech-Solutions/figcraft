//! Guests: people in a file who opened its share link without an account. A server names each
//! after a dish ([`name`]), and the editor draws that dish as their picture ([`dish`]), so everyone
//! in the file can tell guests apart without knowing who they are.

/// The dishes guests are named after, in picture order. Proper names: the same in every language.
pub const DISHES: [&str; 12] =
    ["Rendang", "Nasi Goreng", "Soto", "Sate", "Bakso", "Gado-gado", "Martabak", "Pempek", "Rawon", "Gudeg", "Klepon", "Cendol"];

/// What follows a dish in a guest's name.
pub const MARK: &str = " (Tamu)";

/// The name of the guest with picture `i` (any number: it wraps).
pub fn name(i: usize) -> String {
    format!("{}{MARK}", DISHES[i % DISHES.len()])
}

/// The dish a guest's name (as [`name`] makes it) is after: its picture. None for anyone else.
pub fn dish(name: &str) -> Option<usize> {
    let dish = name.trim().strip_suffix(MARK)?;
    DISHES.iter().position(|d| *d == dish)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guest_s_name_reads_back_as_its_dish_and_nobody_else_s_does() {
        for i in 0..DISHES.len() * 2 {
            assert_eq!(dish(&name(i)), Some(i % DISHES.len()));
        }
        for other in ["Rendang", "Ada (Tamu)", "Soto (Tamu) 2", ""] {
            assert_eq!(dish(other), None, "{other}");
        }
    }
}
