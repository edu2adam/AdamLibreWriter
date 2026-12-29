//! El HTML que usan los programas para copiar y pegar con formato.

mod css;
mod read;
mod write;

pub use read::read;
pub use write::write;

#[cfg(test)]
mod tests;
