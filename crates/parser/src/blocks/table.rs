//! RST *grid tables* — the `+---+---+` / `|` ASCII-art syntax, as opposed to
//! the whitespace-column form handled by [`super::simple_table`].
//!
//! [`grid`] resolves the character art into rows, from the cells
//! [`cell_borders`] traces; [`geometry`] recognizes border lines and extracts
//! a cell's text.

mod cell_borders;
mod geometry;
mod grid;

pub(super) use geometry::is_grid_table_top;
pub(crate) use geometry::{NormalizedCell, normalize_cell_lines};
pub(super) use grid::try_parse_grid_table;
