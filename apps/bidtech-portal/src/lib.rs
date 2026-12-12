//! `bidtech-portal`: FigCraft for Bidtech's team, at one address (docs/bidtech/rencana-hosting.md).
//!
//! - Accounts, teams, folders and per-person permissions ([`db`], [`roles`], [`browse`]).
//! - The collaboration hub with figcraft-server's file store behind the portal's authorization:
//!   people join a file with a ticket the portal gives them ([`hub`]).
//! - The web pages: sign-in, the file list, the editor's page, administration ([`web`]).
//! - Agents over MCP with OAuth: an agent acts for one person, in a worker joined to the hub with
//!   that person's ticket ([`oauth`], [`mcp`]).

pub mod assets;
pub mod auth;
pub mod blobs;
pub mod brief;
pub mod browse;
pub mod checkpoints;
pub mod config;
pub mod db;
pub mod exports;
pub mod fetch;
pub mod fonts;
pub mod hub;
pub mod i18n;
pub mod icons;
pub mod mail;
pub mod mcp;
pub mod oauth;
pub mod proto_html;
pub mod prototype;
pub mod roles;
pub mod s3;
pub mod secret;
pub mod snapshot;
pub mod thumbs;
pub mod web;
