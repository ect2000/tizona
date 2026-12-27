// Modificado en Tizona (2026) a partir de GraimitoPDF 0.1.4: ver NOTICE.md.
//! Tipos comunes a todos los módulos. **Contrato congelado**: cambiarlo afecta a todos los carriles,
//! así que solo lo toca el coordinador (ver ARCHITECTURE.md).
mod coverage;
mod error;
mod geom;
mod limits;
mod paint;
pub mod pool;

pub use coverage::{Coverage, FULL, Span};
pub use error::{Error, Result};
pub use geom::{FillRule, IRect, Matrix, Path, Point, Rect, Seg};
pub use limits::{Budget, try_vec, zeros};
pub use paint::{Paint, Rgba, Solid};
