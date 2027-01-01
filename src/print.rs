//! Printing through the print window of the desktop, which `xdg-desktop-portal` provides.
//!
//! `!Draw` has a window for the number of copies, and leaves the rest to the printer driver.

use crate::portal::{OBJECT, PORTAL};
use futures_lite::StreamExt;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Seek, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicU32, Ordering};
use thiserror::Error;
use zbus::{Connection, DynamicType, Fd, OwnedObjectPath, OwnedVariant, Proxy, Variant};

/// Named values, as the portal takes and gives them.
type Values<'a> = HashMap<&'static str, Variant<'a>>;

/// Why a page was not printed.
#[derive(Debug, Error)]
pub enum PrintError {
    /// The page could not be written for the printer.
    #[error("{0}")]
    File(#[from] io::Error),
    #[error("{0}")]
    Desktop(#[from] zbus::Error),
    /// The program that asks the user stopped.
    #[error("no answer")]
    NoAnswer,
}

/// A page to print.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub title: String,
    /// The portal's name for the window that prints, or nothing.
    pub parent: String,
    /// The name of the paper for the desktop, if it is one of the usual sizes.
    pub paper: Option<String>,
    /// Width and height in millimetres.
    pub size: (f64, f64),
    pub pdf: Vec<u8>,
}

impl Job {
    /// The paper the right way up, and how the page is turned on it.
    fn page_setup(&self) -> Values<'_> {
        let (width, height) = self.size;
        let orientation = if width > height {
            "landscape"
        } else {
            "portrait"
        };
        let name = self.paper.as_deref();
        HashMap::from([
            ("Name", name.unwrap_or("custom").into()),
            ("DisplayName", name.unwrap_or("Paper limits").into()),
            ("Width", width.min(height).into()),
            ("Height", width.max(height).into()),
            ("Orientation", orientation.into()),
        ])
    }
}

/// Asks the user how to print, then prints. Returns false if the user cancels.
pub fn print(job: &Job) -> Result<bool, PrintError> {
    zbus::block_on(send(job))
}

async fn send(job: &Job) -> Result<bool, PrintError> {
    let file = unnamed_file(&job.pdf)?;
    let connection = Connection::session().await?;
    let (parent, title) = (job.parent.as_str(), job.title.as_str());

    let answer = ask(&connection, "PreparePrint", |options| {
        (parent, title, Values::new(), job.page_setup(), options)
    });
    let Some(answer) = answer.await? else {
        return Ok(false);
    };
    // What the user chose stays with the portal, which finds it with this.
    let token = answer.get("token").map(u32::try_from).transpose()?;
    let printed = ask(&connection, "Print", |mut options| {
        options.extend(token.map(|token| ("token", token.into())));
        (parent, title, Fd::from(&file), options)
    });
    Ok(printed.await?.is_some())
}

/// Calls a method of the portal, and waits for the user. `None` if the user cancels.
async fn ask<A: Serialize + DynamicType>(
    connection: &Connection,
    method: &str,
    arguments: impl FnOnce(Values<'static>) -> A,
) -> zbus::Result<Option<HashMap<String, OwnedVariant>>> {
    let token = format!("plingdraw{}", number());
    let sender = connection.unique_name().map(ToString::to_string);
    let sender = sender.unwrap_or_default();
    let sender = sender.trim_start_matches(':').replace('.', "_");
    // The answer comes from an object with a known name, so that it cannot come too early.
    let path = format!("{OBJECT}/request/{sender}/{token}");
    let request = Proxy::new(connection, PORTAL, path, "org.freedesktop.portal.Request").await?;
    let mut answers = request.receive_signal("Response").await?;
    let arguments = arguments(HashMap::from([("handle_token", token.into())]));
    let portal = Proxy::new(connection, PORTAL, OBJECT, "org.freedesktop.portal.Print").await?;
    let _: OwnedObjectPath = portal.call(method, &arguments).await?;
    let none = || zbus::Error::Failure("no answer from the desktop".to_owned());
    let answer = answers.next().await.ok_or_else(none)?;
    let (response, results): (u32, HashMap<String, OwnedVariant>) = answer.body().deserialize()?;
    match response {
        0 => Ok(Some(results)),
        1 => Ok(None),
        _ => Err(zbus::Error::Failure(
            "the desktop could not do it".to_owned(),
        )),
    }
}

/// A different number each time.
fn number() -> u32 {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    COUNT.fetch_add(1, Ordering::Relaxed)
}

/// A file that only this program and those it is given to can read, and that is gone when they
/// have closed it.
fn unnamed_file(contents: &[u8]) -> io::Result<File> {
    let name = format!("plingdraw-print-{}-{}.pdf", std::process::id(), number());
    let path = std::env::temp_dir().join(name);
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true).mode(0o600);
    let mut file = options.open(&path)?;
    std::fs::remove_file(&path)?;
    file.write_all(contents)?;
    file.rewind()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn the_file_to_print_can_be_read_from_its_start() {
        let mut read = String::new();
        let mut file = unnamed_file(b"a page").unwrap();
        file.read_to_string(&mut read).unwrap();
        assert_eq!(read, "a page");
    }

    #[test]
    fn the_paper_is_upright_and_the_page_is_turned() {
        let job = Job {
            title: String::new(),
            parent: String::new(),
            paper: Some("iso_a4".to_owned()),
            size: (297.0, 210.0),
            pdf: Vec::new(),
        };
        let setup = job.page_setup();
        assert_eq!(setup["Width"], Variant::from(210.0));
        assert_eq!(setup["Height"], Variant::from(297.0));
        assert_eq!(setup["Orientation"], Variant::from("landscape"));
    }
}
