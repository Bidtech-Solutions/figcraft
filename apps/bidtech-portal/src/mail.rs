//! Email: invitations to people who don't have an account yet. Sent over SMTP
//! ([`crate::config::Smtp`]); each message has an HTML part, styled inline as mail clients need, and
//! a plain-text part. Without a mail server the portal shows the invite link to pass on instead.

use std::sync::{Arc, Mutex, PoisonError};

use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{SmtpTransport, Transport};
use maud::{DOCTYPE, html};

use crate::config::{Smtp, SmtpSecurity};
use crate::i18n::Lang;

/// A message to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub text: String,
}

/// Where mail goes.
pub trait Outbox: Send + Sync {
    fn send(&self, mail: &Mail) -> Result<(), String>;
}

/// The mail server.
pub struct SmtpOutbox {
    transport: SmtpTransport,
    from: Mailbox,
}

impl SmtpOutbox {
    pub fn new(cfg: &Smtp) -> Result<SmtpOutbox, String> {
        let from: Mailbox = cfg.from.parse().map_err(|e| format!("PORTAL_MAIL_FROM: {e}"))?;
        let tls = || TlsParameters::new(cfg.host.clone()).map_err(|e| format!("PORTAL_SMTP_HOST: {e}"));
        let mut b = SmtpTransport::builder_dangerous(&cfg.host).port(cfg.port).tls(match cfg.security {
            SmtpSecurity::StartTls => Tls::Required(tls()?),
            SmtpSecurity::Tls => Tls::Wrapper(tls()?),
            SmtpSecurity::None => Tls::None,
        });
        if let (Some(user), Some(password)) = (&cfg.user, &cfg.password) {
            b = b.credentials(Credentials::new(user.clone(), password.clone()));
        }
        Ok(SmtpOutbox { transport: b.timeout(Some(std::time::Duration::from_secs(20))).build(), from })
    }
}

impl Outbox for SmtpOutbox {
    fn send(&self, mail: &Mail) -> Result<(), String> {
        let to: Mailbox = mail.to.parse().map_err(|e| format!("{e}"))?;
        let message = lettre::Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(&mail.subject)
            .multipart(MultiPart::alternative_plain_html(mail.text.clone(), mail.html.clone()))
            .map_err(|e| e.to_string())?;
        self.transport.send(&message).map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Keeps what it is given (tests, and a look at what would go out).
#[derive(Default)]
pub struct Kept(Mutex<Vec<Mail>>);

impl Kept {
    pub fn sent(&self) -> Vec<Mail> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Outbox for Kept {
    fn send(&self, mail: &Mail) -> Result<(), String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(mail.clone());
        Ok(())
    }
}

/// The outbox for `smtp`, if one is set up.
pub fn outbox(smtp: Option<&Smtp>) -> Result<Option<Arc<dyn Outbox>>, String> {
    Ok(match smtp {
        Some(cfg) => Some(Arc::new(SmtpOutbox::new(cfg)?)),
        None => None,
    })
}

/// What an invitation says.
pub struct Invitation<'a> {
    pub to: &'a str,
    /// Who invites.
    pub from_name: &'a str,
    /// What they share, if anything (a file or folder name), and the access it gives.
    pub item: Option<(&'a str, &'a str)>,
    /// Where to accept it.
    pub link: &'a str,
    pub days: i64,
}

/// The invitation email, in `lang`.
pub fn invitation(lang: Lang, inv: &Invitation<'_>) -> Mail {
    let headline = match inv.item {
        Some((item, _)) => {
            lang.t("{name} shared \u{201c}{item}\u{201d} with you on FigCraft").replace("{name}", inv.from_name).replace("{item}", item)
        }
        None => lang.f("{} invited you to FigCraft", inv.from_name),
    };
    let subject = headline.clone();
    let access = inv.item.map(|(_, role)| lang.f("You can open it as: {}", role));
    let expires = lang.f("The invitation works for {} days. If you didn't expect it, ignore this email.", &inv.days.to_string());
    let button = lang.t("Accept the invitation");
    let fallback = lang.t("Or open this address:");
    // Inline styles only: mail clients drop stylesheets. FigCraft's green, dark ink on it (7.4:1).
    let html = html! {
        (DOCTYPE)
        html lang=(lang.code()) {
            head { meta charset="utf-8"; meta name="viewport" content="width=device-width, initial-scale=1"; title { (subject) } }
            body style="margin:0;padding:0;background:#f5f5f5;font-family:Inter,'Segoe UI',Arial,sans-serif;color:#1e1e1e;" {
                table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#f5f5f5;padding:32px 12px;" {
                    tr { td align="center" {
                        table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:520px;background:#ffffff;border:1px solid #e6e6e6;border-radius:12px;" {
                            tr { td style="padding:28px 32px 8px;font-size:22px;font-weight:600;letter-spacing:-0.01em;" {
                                "Fig" span style="color:#007a56;" { "Craft" } span style="color:#6e6e6e;font-weight:400;font-size:14px;" { " Bidtech" }
                            } }
                            tr { td style="padding:12px 32px 0;font-size:18px;font-weight:600;line-height:1.4;" { (headline) } }
                            @if let Some(a) = &access { tr { td style="padding:8px 32px 0;font-size:14px;color:#6e6e6e;" { (a) } } }
                            tr { td style="padding:24px 32px;" {
                                a href=(inv.link) style="display:inline-block;background:#02da96;color:#07352a;font-weight:600;font-size:14px;text-decoration:none;padding:12px 22px;border-radius:8px;" { (button) }
                            } }
                            tr { td style="padding:0 32px;font-size:12px;color:#6e6e6e;line-height:1.5;" {
                                (fallback) br; a href=(inv.link) style="color:#007a56;word-break:break-all;" { (inv.link) }
                            } }
                            tr { td style="padding:20px 32px 28px;font-size:12px;color:#6e6e6e;line-height:1.5;border-top:1px solid #e6e6e6;margin-top:20px;" { (expires) } }
                        }
                    } }
                }
            }
        }
    };
    let text =
        [Some(headline.clone()), access.clone(), Some(String::new()), Some(format!("{button}: {}", inv.link)), Some(String::new()), Some(expires)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n");
    Mail { to: inv.to.to_string(), subject, html: html.into_string(), text }
}

/// The email with a one-time code for a new password, in `lang`: `code` works for `minutes`.
pub fn reset_code(lang: Lang, to: &str, name: &str, code: &str, minutes: i64) -> Mail {
    let subject = lang.f("Your FigCraft code: {}", code);
    let hello = lang.f("Hello {},", name);
    let what = lang.t("Use this code to choose a new password for FigCraft:");
    let expires =
        lang.f("It works for {} minutes, once. If you didn't ask for it, ignore this email: your password stays as it is.", &minutes.to_string());
    let html = html! {
        (DOCTYPE)
        html lang=(lang.code()) {
            head { meta charset="utf-8"; meta name="viewport" content="width=device-width, initial-scale=1"; title { (subject) } }
            body style="margin:0;padding:0;background:#f5f5f5;font-family:Inter,'Segoe UI',Arial,sans-serif;color:#1e1e1e;" {
                table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#f5f5f5;padding:32px 12px;" {
                    tr { td align="center" {
                        table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:520px;background:#ffffff;border:1px solid #e6e6e6;border-radius:12px;" {
                            tr { td style="padding:28px 32px 8px;font-size:22px;font-weight:600;letter-spacing:-0.01em;" {
                                "Fig" span style="color:#007a56;" { "Craft" } span style="color:#6e6e6e;font-weight:400;font-size:14px;" { " Bidtech" }
                            } }
                            tr { td style="padding:12px 32px 0;font-size:15px;line-height:1.5;" { (hello) br; (what) } }
                            tr { td align="center" style="padding:24px 32px;" {
                                span style="display:inline-block;font-size:32px;font-weight:600;letter-spacing:8px;padding:14px 24px;border-radius:10px;background:#e0fbf1;color:#07352a;font-family:Consolas,'Courier New',monospace;" { (code) }
                            } }
                            tr { td style="padding:0 32px 28px;font-size:12px;color:#6e6e6e;line-height:1.5;" { (expires) } }
                        }
                    } }
                }
            }
        }
    };
    let text = format!("{hello}\n{what}\n\n    {code}\n\n{expires}\n");
    Mail { to: to.to_string(), subject, html: html.into_string(), text }
}
