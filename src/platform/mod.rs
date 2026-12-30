#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
pub use linux::*;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
