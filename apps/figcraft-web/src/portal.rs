//! Portal mode (Bidtech's portal, `apps/bidtech-portal`): the portal serves this page for one file
//! and names it in meta tags:
//!
//! - `bidtech-join`: the invite link to the file, with a ticket for this page only;
//! - `bidtech-user`: the signed-in person's name, which signs their edits and comments.
//!
//! The page then starts with no document and joins that file straight away. The Join dialog is
//! skipped: it would show the link, and with it the ticket. The link is followed only when it
//! names the page's own server (`figcraft-server`), so a page can't send its people elsewhere.

use figcraft_collab_net::{Endpoint, Invite};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Portal {
    /// The invite link to join.
    pub join: String,
    /// The name to work under (empty: keep the one the browser has).
    pub user: String,
}

impl Portal {
    /// Portal mode, when the page asks for it: `meta` reads a meta tag's content, `page_server` is
    /// the page's own server ([`crate::query::page_server`]).
    pub fn read(meta: impl Fn(&str) -> Option<String>, page_server: &str) -> Option<Portal> {
        let join = meta("bidtech-join")?.trim().to_string();
        let invite = Invite::parse(&join).ok()?;
        let (own, _) = Endpoint::parse(page_server).ok()?;
        if invite.server.url() != own.url() {
            log::warn!("the page's join link names another server; not joining");
            return None;
        }
        let user: String = meta("bidtech-user").unwrap_or_default().trim().chars().filter(|c| !c.is_control()).take(100).collect();
        Some(Portal { join, user })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "wss://figcraft.example.id/ws/";

    fn link(server: &str) -> String {
        format!("figcraft://join?server={server}&file=f1&token={}", "T".repeat(43))
    }

    fn page(join: &str, user: &str) -> impl Fn(&str) -> Option<String> {
        let (join, user) = (join.to_string(), user.to_string());
        move |name| match name {
            "bidtech-join" => Some(join.clone()),
            "bidtech-user" => Some(user.clone()),
            _ => None,
        }
    }

    #[test]
    fn a_portal_page_joins_its_own_server_s_file_under_the_account_s_name() {
        let p = Portal::read(page(&link(SERVER), " Ada\u{7} "), SERVER).unwrap();
        assert_eq!((p.join, p.user.as_str()), (link(SERVER), "Ada"));
    }

    #[test]
    fn a_link_to_another_server_is_not_followed() {
        assert!(Portal::read(page(&link("wss://elsewhere.example/ws/"), "Ada"), SERVER).is_none());
        assert!(Portal::read(page("not a link", "Ada"), SERVER).is_none());
        assert!(Portal::read(|_| None, SERVER).is_none(), "an ordinary page");
    }
}
