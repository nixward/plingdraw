//! What `xdg-desktop-portal` offers on this desktop.

use zbus::{Connection, Proxy};

pub(crate) const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub(crate) const OBJECT: &str = "/org/freedesktop/portal/desktop";

/// Whether the portal is there, and has something behind it for this interface. This starts the
/// portal if it is not running yet.
pub(crate) fn has(interface: &str) -> bool {
    let version = async {
        let connection = Connection::session().await?;
        let portal = Proxy::new(&connection, PORTAL, OBJECT, interface).await?;
        portal.get_property::<u32>("version").await
    };
    zbus::block_on(version).is_ok()
}
