//! What to print, for the printing of each system in `src/platform`.
//!
//! `!Draw` has a window for the number of copies, and leaves the rest to the printer driver.

use std::io;
use thiserror::Error;

/// Why a page was not printed.
#[derive(Debug, Error)]
pub enum PrintError {
    /// The page could not be written for the printer.
    #[error("{0}")]
    File(#[from] io::Error),
    #[error("{0}")]
    Desktop(String),
    /// The program that asks the user stopped.
    #[error("no answer")]
    NoAnswer,
    #[error("that does not work on this system yet")]
    Missing,
}

/// A page to print.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub title: String,
    /// The desktop's name for the window that prints, or nothing.
    pub parent: String,
    /// The name of the paper for the desktop, if it is one of the usual sizes.
    pub paper: Option<String>,
    /// Width and height in millimetres.
    pub size: (f64, f64),
    pub pdf: Vec<u8>,
}
