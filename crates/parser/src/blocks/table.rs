//! RST *grid tables* — the `+---+---+` / `|` ASCII-art syntax, as opposed to
//! the whitespace-column form handled by [`super::simple_table`].
//!
//! [`grid`] resolves the character art into rows, from the cells
//! [`cell_borders`] traces; [`grid_extent`] finds where the table ends;
//! [`geometry`] recognizes border lines. What simple tables share is here as
//! well: [`cell_area`] reads the text of one cell, and [`table_end`] checks what
//! follows the table.

mod cell_area;
mod cell_borders;
mod geometry;
mod grid;
mod grid_extent;
mod table_end;

pub(super) use cell_area::CellArea;
pub(super) use geometry::is_grid_table_top;
pub(super) use grid::try_parse_grid_table;
pub(super) use table_end::report_no_blank_line_after_table;
