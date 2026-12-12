//! What the showcase server says about when people are busy, and the rooms it lists: the data
//! behind the scheduling assistant in a screenshot run. Busy times sit on the current week's
//! weekdays in Europe/Amsterdam, like the calendar's events, so the assistant shows a week with
//! free gaps whichever day it is captured. One person's calendar is not shared with the account,
//! so a row of the grid shows what an unknown answer looks like.

use std::collections::HashMap;

use engine_api::{
    AccountId, BusyKind, BusyPeriod, BusyUnknown, CalendarAddress, FreeBusy, FreeBusyQuery,
    FreeBusyReport, ProviderResult, Room, RoomCoverage, RoomList, Rooms, UtcRange,
    resolve_instant_in,
};
use engine_core::time::UtcDateTime;
use time::OffsetDateTime;

use super::{
    ShowcaseLocale,
    calendar::{FRI, MON, THU, TUE, WED, zoned_wd},
};

/// The address whose calendar the account cannot read.
const NOT_SHARED: &str = "daniel.owusu@northwind.example";

/// The accounts of the dataset, free throughout.
const OWN_ACCOUNTS: [&str; 2] = ["eva.jansen@example.com", "eva@northwind.example"];

/// Whether the showcase directory holds `address` with nothing in the diary: the accounts and
/// everybody with a portrait. Anybody else is not found.
fn is_known_and_free(address: &str) -> bool {
    OWN_ACCOUNTS.contains(&address) || crate::showcase_people::portrait(address).is_some()
}

/// A person's busy times on weekdays: (weekday, start hour:minute, end hour:minute, kind).
type Busy = (i64, (u8, u8), (u8, u8), BusyKind);

/// Rooms: address and capacity; the name is in [`room_names`].
const ROOMS: [(&str, u32); 3] = [
    ("room.amstel@northwind.example", 8),
    ("room.vecht@northwind.example", 4),
    ("room.ij@northwind.example", 12),
];

/// The names the three rooms carry in each language.
fn room_names(locale: ShowcaseLocale) -> [&'static str; 3] {
    match locale {
        ShowcaseLocale::En => ["Amstel room", "Vecht room", "IJ boardroom"],
        ShowcaseLocale::Nl => ["Amstelkamer", "Vechtkamer", "IJ-boardroom"],
        ShowcaseLocale::De => ["Raum Amstel", "Raum Vecht", "Sitzungssaal IJ"],
        ShowcaseLocale::Fr => ["Salle Amstel", "Salle Vecht", "Salle du conseil IJ"],
        ShowcaseLocale::Es => ["Sala Amstel", "Sala Vecht", "Sala de juntas IJ"],
        ShowcaseLocale::It => ["Sala Amstel", "Sala Vecht", "Sala del consiglio IJ"],
        ShowcaseLocale::Pt => ["Sala Amstel", "Sala Vecht", "Sala de reuniões IJ"],
    }
}

/// The room the design sync is booked in, and its name in `locale`. Not the Amstel room: the
/// clients' UI tests add that one to the meeting themselves.
pub(super) fn meeting_room(locale: ShowcaseLocale) -> (&'static str, &'static str) {
    (ROOMS[1].0, room_names(locale)[1])
}

fn people() -> Vec<(&'static str, Vec<Busy>)> {
    vec![
        (
            "sofia.ruiz@northwind.example",
            vec![
                (MON, (9, 0), (10, 30), BusyKind::Busy),
                (MON, (17, 30), (18, 30), BusyKind::Busy),
                (TUE, (13, 0), (15, 0), BusyKind::Busy),
                (WED, (10, 0), (12, 0), BusyKind::Tentative),
                (THU, (9, 0), (17, 0), BusyKind::OutOfOffice),
                (FRI, (14, 0), (15, 0), BusyKind::Busy),
            ],
        ),
        (
            "tom.devries@northwind.example",
            vec![
                (MON, (11, 0), (12, 0), BusyKind::Busy),
                (MON, (14, 30), (15, 30), BusyKind::Tentative),
                (TUE, (9, 30), (11, 0), BusyKind::Busy),
                (WED, (13, 0), (17, 0), BusyKind::WorkingElsewhere),
                (FRI, (10, 0), (11, 30), BusyKind::Busy),
            ],
        ),
        (
            "amara.mensah@northwind.example",
            vec![
                (MON, (14, 0), (16, 0), BusyKind::Busy),
                (TUE, (10, 0), (10, 30), BusyKind::Busy),
                (WED, (9, 0), (10, 0), BusyKind::Busy),
                (THU, (11, 0), (12, 30), BusyKind::Tentative),
            ],
        ),
        (
            "room.amstel@northwind.example",
            vec![
                (MON, (9, 0), (12, 0), BusyKind::Busy),
                (WED, (13, 0), (15, 0), BusyKind::Busy),
            ],
        ),
        (
            "room.vecht@northwind.example",
            vec![
                (MON, (12, 30), (14, 0), BusyKind::Busy),
                (TUE, (9, 0), (17, 0), BusyKind::Busy),
            ],
        ),
    ]
}

/// The showcase server's answers about busy times and rooms.
pub(crate) struct Availability {
    busy: HashMap<&'static str, Vec<BusyPeriod>>,
    rooms: RoomList,
}

/// The availability of the showcase's people in the week of `now`, with rooms named for
/// `locale`.
pub(crate) fn availability(locale: ShowcaseLocale, now: OffsetDateTime) -> Availability {
    let zone = engine_api::TimeZoneId::iana("Europe/Amsterdam").expect("a known zone");
    let instant = |weekday: i64, (hour, minute): (u8, u8)| -> UtcDateTime {
        resolve_instant_in(&zoned_wd(now, weekday, hour, minute), &zone)
            .expect("a representable wall clock")
    };
    let busy = people()
        .into_iter()
        .map(|(address, periods)| {
            let periods = periods
                .into_iter()
                .filter_map(|(day, start, end, kind)| {
                    let span = UtcRange::new(instant(day, start), instant(day, end)).ok()?;
                    Some(BusyPeriod::new(span, kind))
                })
                .collect();
            (address, periods)
        })
        .collect();
    let rooms = ROOMS
        .iter()
        .zip(room_names(locale))
        .map(|((address, capacity), name)| {
            Room::new(CalendarAddress::parse(address).expect("a valid address"))
                .with_name(name)
                .with_capacity(*capacity)
        })
        .collect();
    Availability {
        busy,
        rooms: RoomList::new(rooms, RoomCoverage::Complete),
    }
}

#[async_trait::async_trait]
impl FreeBusy for Availability {
    async fn busy_times(
        &self,
        _account: &AccountId,
        query: &FreeBusyQuery,
    ) -> ProviderResult<FreeBusyReport> {
        let mut report = FreeBusyReport::builder(query);
        for address in query.addresses() {
            let key = address.as_str().to_ascii_lowercase();
            let _ = if key == NOT_SHARED {
                report.unknown(address, BusyUnknown::NotPermitted, None)
            } else if let Some(periods) = self.busy.get(key.as_str()) {
                report.answered(address, *query.range(), periods.clone())
            } else if is_known_and_free(&key) {
                report.answered(address, *query.range(), Vec::new())
            } else {
                // An address the directory does not hold is not free: it is not found.
                report.unknown(address, BusyUnknown::NotFound, None)
            };
        }
        Ok(report.finish())
    }
}

#[async_trait::async_trait]
impl Rooms for Availability {
    async fn list_rooms(&self, _account: &AccountId) -> ProviderResult<RoomList> {
        Ok(self.rooms.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> OffsetDateTime {
        super::super::seeded_now(&engine_api::TimeZoneId::iana("Europe/Amsterdam").unwrap())
    }

    fn query(addresses: &[&str]) -> FreeBusyQuery {
        let start: UtcDateTime = "2020-01-01T00:00:00Z".parse().unwrap();
        let end: UtcDateTime = "2040-01-01T00:00:00Z".parse().unwrap();
        FreeBusyQuery::new(
            UtcRange::new(start, end).unwrap(),
            addresses
                .iter()
                .map(|address| CalendarAddress::parse(address).unwrap()),
        )
        .unwrap()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
    )]
    #[tokio::test]
    async fn every_locale_lists_three_named_rooms_and_one_person_is_not_shared() {
        let account = AccountId::try_from("me@northwind.example").unwrap();
        for locale in [
            ShowcaseLocale::En,
            ShowcaseLocale::Nl,
            ShowcaseLocale::De,
            ShowcaseLocale::Fr,
            ShowcaseLocale::Es,
            ShowcaseLocale::It,
            ShowcaseLocale::Pt,
        ] {
            let data = availability(locale, now());
            let rooms = data.list_rooms(&account).await.unwrap();
            assert_eq!(rooms.rooms.len(), 3);
            assert!(rooms.rooms.iter().all(|room| room.name.is_some()));
            let report = data
                .busy_times(
                    &account,
                    &query(&["sofia.ruiz@northwind.example", NOT_SHARED]),
                )
                .await
                .unwrap();
            let sofia = CalendarAddress::parse("sofia.ruiz@northwind.example").unwrap();
            assert!(matches!(
                report.get(&sofia),
                Some(engine_api::PersonBusy::Answered { periods, .. }) if periods.len() == 6
            ));
            let stranger = CalendarAddress::parse("nobody@nowhere.example").unwrap();
            let lost = data
                .busy_times(&account, &query(&["nobody@nowhere.example"]))
                .await
                .unwrap();
            assert!(matches!(
                lost.get(&stranger),
                Some(engine_api::PersonBusy::Unknown {
                    reason: BusyUnknown::NotFound,
                    ..
                })
            ));
            let owusu = CalendarAddress::parse(NOT_SHARED).unwrap();
            assert!(matches!(
                report.get(&owusu),
                Some(engine_api::PersonBusy::Unknown { .. })
            ));
        }
    }
}
