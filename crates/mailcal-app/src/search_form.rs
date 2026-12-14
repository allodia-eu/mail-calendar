//! The search form's fields as a query, and a query read back into them (`docs/search.md`,
//! rules 13 and 14). The query language is the engine's: it parses the text and writes it back,
//! so which value needs quotes is decided there and nowhere else.

use engine_api::{CalendarDate, MailQuery, Provider, ScopedTerm, TextField, to_local};
use mailcal_viewmodel::{SearchDate, SearchForm};

use crate::{App, helpers::now_utc};

impl<P: Provider> App<P> {
    /// The query `form` asks for, as the person could have typed it in the search field.
    #[must_use]
    pub fn search_query(&self, form: &SearchForm) -> String {
        query_of(form, self.today())
    }

    /// `query` read into the form's fields, to open the form on the search in the field. What the
    /// form has no field for stays in `keywords`.
    #[must_use]
    pub fn search_form(&self, query: &str) -> SearchForm {
        form_of(query, self.today())
    }

    /// Today in the person's display zone: the day a date preset counts back from.
    fn today(&self) -> CalendarDate {
        let local = now_utc()
            .ok()
            .and_then(|now| to_local(now, &self.active_zone()).ok());
        local
            .and_then(|local| CalendarDate::new(local.year(), local.month(), local.day()).ok())
            .unwrap_or_else(|| {
                let now = time::OffsetDateTime::now_utc();
                CalendarDate::new(now.year(), now.month() as u8, now.day())
                    .expect("the system clock names a real day")
            })
    }
}

/// `form` as a query. `keywords` is read as the query language itself; one that does not parse
/// (an unclosed quote) is read as plain words.
pub(crate) fn query_of(form: &SearchForm, today: CalendarDate) -> String {
    let mut query = MailQuery::parse(&form.keywords).unwrap_or_else(|_| {
        let mut words = MailQuery::default();
        words.text.unscoped = form
            .keywords
            .split(|ch: char| ch == '"' || ch.is_whitespace())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        words
    });
    query.from.extend(people(&form.from));
    query.to.extend(people(&form.to));
    query
        .text
        .scoped
        .extend(words(&form.subject).into_iter().map(|text| ScopedTerm {
            field: TextField::Subject,
            text,
        }));
    if let Some(since) = form.date.since(today) {
        query.after = Some(since);
    }
    if form.has_attachment {
        query.has_attachment = Some(true);
    }
    query.to_string()
}

/// `text` read into the form. A query that does not parse goes to `keywords` whole.
pub(crate) fn form_of(text: &str, today: CalendarDate) -> SearchForm {
    let Ok(mut query) = MailQuery::parse(text) else {
        return SearchForm {
            keywords: text.trim().to_owned(),
            ..SearchForm::default()
        };
    };
    let (subject, other): (Vec<ScopedTerm>, Vec<ScopedTerm>) =
        std::mem::take(&mut query.text.scoped)
            .into_iter()
            .partition(|term| term.field == TextField::Subject);
    query.text.scoped = other;
    // A first day reads as a preset only alone and only on the day it stands for; any other range
    // stays in the keywords, where it is shown as typed.
    let date = match (query.after, query.before) {
        (Some(after), None) => SearchDate::starting(after, today),
        _ => None,
    };
    if date.is_some() {
        query.after = None;
    }
    let has_attachment = query.has_attachment == Some(true);
    if has_attachment {
        query.has_attachment = None;
    }
    SearchForm {
        from: std::mem::take(&mut query.from).join(", "),
        to: std::mem::take(&mut query.to).join(", "),
        subject: subject
            .iter()
            .map(|term| phrase(&term.text))
            .collect::<Vec<_>>()
            .join(" "),
        date: date.unwrap_or_default(),
        has_attachment,
        keywords: query.to_string(),
    }
}

/// The people in a From or To field: separated by commas or semicolons.
fn people(field: &str) -> impl Iterator<Item = String> + '_ {
    field
        .split([',', ';'])
        .map(str::trim)
        .filter(|person| !person.is_empty())
        .map(str::to_owned)
}

/// The words of a subject field, each one a term the subject must hold; text in double quotes is
/// one phrase. An unclosed quote runs to the end.
fn words(field: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (index, part) in field.split('"').enumerate() {
        if index % 2 == 1 {
            let phrase = part.trim();
            if !phrase.is_empty() {
                out.push(phrase.to_owned());
            }
        } else {
            out.extend(part.split_whitespace().map(str::to_owned));
        }
    }
    out
}

/// A subject term as the subject field shows it: a phrase in quotes.
fn phrase(text: &str) -> String {
    if text.contains(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
#[path = "search_form_tests.rs"]
mod tests;
