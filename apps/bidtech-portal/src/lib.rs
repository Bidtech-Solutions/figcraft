//! `bidtech-portal`: FigCraft for Bidtech's team, at one address (docs/bidtech/rencana-hosting.md).
//!
//! - Accounts, teams, folders and per-person permissions ([`db`], [`roles`]).
//! - The collaboration hub with figcraft-server's file store behind the portal's authorization:
//!   people join a file with a ticket the portal gives them ([`hub`]).

pub mod db;
pub mod hub;
pub mod roles;
pub mod secret;
