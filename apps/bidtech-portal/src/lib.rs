//! `bidtech-portal`: FigCraft for Bidtech's team, at one address (docs/bidtech/rencana-hosting.md).
//!
//! - Accounts, teams, folders and per-person permissions ([`db`], [`roles`], [`browse`]).
//! - The collaboration hub with figcraft-server's file store behind the portal's authorization:
//!   people join a file with a ticket the portal gives them ([`hub`]).
//! - The web pages: sign-in, the file list, the editor's page, administration ([`web`]).

pub mod auth;
pub mod browse;
pub mod config;
pub mod db;
pub mod hub;
pub mod i18n;
pub mod roles;
pub mod secret;
pub mod web;
