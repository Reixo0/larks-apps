//! The phone's clock, through systemd's timedated
//! (`org.freedesktop.timedate1` on the system bus): its time zone, whether
//! it keeps the time from the network, and the time itself when it does
//! not. The 24-hour clock is Larks's, in its settings document.

use larks_look::words::{fill, tr};
use std::time::{SystemTime, UNIX_EPOCH};

use zbus::Connection;
use zbus::zvariant::OwnedValue;

const NAME: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";

/// Where the tz database is.
const DATABASE: &str = "/usr/share/zoneinfo";

/// A time zone to pick.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// As the tz database names it: "Europe/Rome".
    pub id: String,
    pub city: String,
    /// Empty for UTC.
    pub country: String,
    /// Seconds east of UTC, now.
    pub offset: i32,
}

impl Zone {
    /// The zone `id`, whatever the table says of it.
    pub fn named(id: &str) -> Self {
        Zone {
            id: id.to_owned(),
            city: city(id),
            country: String::new(),
            offset: offset(id).unwrap_or_default(),
        }
    }

    /// "GMT+05:30".
    pub fn offset_text(&self) -> String {
        let minutes = self.offset.abs() / 60;
        let sign = if self.offset < 0 { '-' } else { '+' };
        format!("GMT{sign}{:02}:{:02}", minutes / 60, minutes % 60)
    }

    /// Whether `wanted`, in lower case and without accents, is in its names
    /// or its offset.
    fn is(&self, wanted: &str) -> bool {
        [&self.city, &self.country, &self.id, &self.offset_text()]
            .iter()
            .any(|name| plain(name).contains(wanted))
    }
}

/// `text` as it is searched: lower case, no accents, spaces for underscores.
fn plain(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            '_' => ' ',
            c => c,
        })
        .collect()
}

/// Every zone of the tz database people live in, by city, with UTC.
pub fn zones() -> Vec<Zone> {
    let read = |name: &str| std::fs::read_to_string(format!("{DATABASE}/{name}")).unwrap_or_default();
    let mut zones = listed(&read("zone.tab"), &read("iso3166.tab"), offset);
    zones.push(Zone { id: "UTC".into(), city: "UTC".into(), country: String::new(), offset: 0 });
    zones.sort_by_cached_key(|zone| plain(&zone.city));
    zones
}

/// The zones of a `zone.tab`, with the countries' names from `iso3166.tab`.
fn listed(zones: &str, countries: &str, offset: impl Fn(&str) -> Option<i32>) -> Vec<Zone> {
    let country = |code: &str| {
        countries
            .lines()
            .find_map(|line| line.strip_prefix(code)?.strip_prefix('\t'))
            .unwrap_or(code)
            .to_owned()
    };
    zones
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let (code, id) = (columns.next()?, columns.nth(1)?);
            Some(Zone {
                id: id.to_owned(),
                city: city(id),
                country: country(code),
                offset: offset(id)?,
            })
        })
        .collect()
}

/// Seconds east of UTC in `zone` now, summer time and all.
fn offset(zone: &str) -> Option<i32> {
    let zone = jiff::tz::TimeZone::get(zone).ok()?;
    Some(zone.to_offset(jiff::Timestamp::now()).seconds())
}

/// The zones `typed` finds, all of them when it says nothing.
pub fn found<'a>(zones: &'a [Zone], typed: &str) -> Vec<&'a Zone> {
    let wanted = plain(typed);
    zones.iter().filter(|zone| zone.is(&wanted)).collect()
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// As the tz database names it: "Europe/Rome".
    pub zone: String,
    /// The time comes from the network.
    pub network: bool,
    /// Whether there is a service that would keep it.
    pub can_network: bool,
}

/// A zone's city: its last part, as people write it.
pub fn city(zone: &str) -> String {
    match zone {
        "America/Sao_Paulo" => "São Paulo".to_owned(),
        _ => zone.rsplit('/').next().unwrap_or(zone).replace('_', " "),
    }
}

async fn property(bus: &Connection, name: &str) -> zbus::Result<OwnedValue> {
    bus.call_method(
        Some(NAME),
        PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &(NAME, name),
    )
    .await?
    .body()
    .deserialize()
}

/// What timedated says; None when it does not answer.
pub async fn read() -> Option<State> {
    let bus = Connection::system().await.ok()?;
    let zone = String::try_from(property(&bus, "Timezone").await.ok()?).ok()?;
    let flag = async |name| {
        property(&bus, name)
            .await
            .ok()
            .and_then(|value| bool::try_from(value).ok())
            .unwrap_or(false)
    };
    Some(State {
        zone,
        network: flag("NTP").await,
        can_network: flag("CanNTP").await,
    })
}

/// Calls one of timedated's methods. Larks's polkit agent asks for a
/// password where the phone's rules do not allow the change outright.
async fn call<B>(method: &str, body: &B) -> Result<(), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let bus = Connection::system()
        .await
        .map_err(|error| error.to_string())?;
    bus.call_method(Some(NAME), PATH, Some(NAME), method, body)
        .await
        .map(drop)
        .map_err(|error| match error {
            zbus::Error::MethodError(name, _, _)
                if name.as_str()
                    == "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired"
                    || name.as_str().ends_with("AccessDenied") =>
            {
                "Not allowed".to_owned()
            }
            zbus::Error::MethodError(_, Some(said), _) => said,
            error => error.to_string(),
        })
}

pub async fn set_zone(zone: &str) -> Result<(), String> {
    call("SetTimezone", &(zone, true)).await
}

pub async fn set_network(on: bool) -> Result<(), String> {
    call("SetNTP", &(on, true)).await
}

/// Sets the clock to `seconds` since the epoch, UTC.
pub async fn set_time(seconds: i64) -> Result<(), String> {
    call("SetTime", &(seconds * 1_000_000, false, true)).await
}

/// The local time now, as broken down by the C library: the time zone
/// timedated set is the one `localtime_r` reads.
pub fn now() -> libc::tm {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as libc::time_t);
    local(seconds)
}

/// Seconds since the epoch, now.
pub fn seconds_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

unsafe extern "C" {
    /// The C library's; the libc crate does not bind it.
    fn tzset();
}

pub fn local(seconds: libc::time_t) -> libc::tm {
    // SAFETY: tzset reads the environment and /etc/localtime again, which
    // localtime_r alone does once only; localtime_r writes only into `tm`.
    unsafe {
        tzset();
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut tm);
        tm
    }
}

/// `tm`, local, as seconds since the epoch.
fn seconds(mut tm: libc::tm) -> i64 {
    tm.tm_isdst = -1;
    // SAFETY: mktime normalises the fields of a valid `tm` in place.
    unsafe { libc::mktime(&mut tm) as i64 }
}

/// The date as typed, "2026-10-22", and the time of day now: seconds since
/// the epoch; None when it is no date.
pub fn with_date(typed: &str) -> Option<i64> {
    let mut parts = typed.trim().splitn(3, ['-', '/', '.']);
    let year: i32 = parts.next()?.trim().parse().ok()?;
    let month: i32 = parts.next()?.trim().parse().ok()?;
    let day: i32 = parts.next()?.trim().parse().ok()?;
    if !(2000..=2100).contains(&year) || !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    let mut tm = now();
    tm.tm_year = year - 1900;
    tm.tm_mon = month - 1;
    tm.tm_mday = day;
    let seconds = seconds(tm);
    // A day past the month's end rolls into the next one.
    (local(seconds as libc::time_t).tm_mday == day).then_some(seconds)
}

/// Today at the time as typed, "17:45": seconds since the epoch; None when
/// it is no time.
pub fn with_time(typed: &str) -> Option<i64> {
    let minutes = minutes(typed)?;
    let mut tm = now();
    tm.tm_hour = minutes / 60;
    tm.tm_min = minutes % 60;
    tm.tm_sec = 0;
    Some(seconds(tm))
}

/// "17:45" as minutes from midnight.
pub fn minutes(typed: &str) -> Option<i32> {
    let (hour, minute) = typed.trim().split_once([':', '.'])?;
    let (hour, minute): (i32, i32) = (hour.trim().parse().ok()?, minute.trim().parse().ok()?);
    ((0..24).contains(&hour) && (0..60).contains(&minute)).then_some(hour * 60 + minute)
}

/// Minutes from midnight as [`time_text`] writes them.
pub fn minutes_text(minutes: i64, twenty_four: bool) -> String {
    let minutes = minutes.clamp(0, 24 * 60 - 1) as i32;
    let mut tm = now();
    tm.tm_hour = minutes / 60;
    tm.tm_min = minutes % 60;
    time_text(&tm, twenty_four)
}

/// The local day of `ms` milliseconds since the epoch: "2026-10-23".
pub fn day_of(ms: i64) -> String {
    date_text(&local((ms / 1000) as libc::time_t))
}

/// "2026-10-22".
pub fn date_text(tm: &libc::tm) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday
    )
}

/// "17:45", or "5:45 PM" on a 12-hour clock.
pub fn time_text(tm: &libc::tm, twenty_four: bool) -> String {
    if twenty_four {
        return format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
    }
    let hour = match tm.tm_hour % 12 {
        0 => 12,
        hour => hour,
    };
    let half = tr(if tm.tm_hour < 12 { "AM" } else { "PM" });
    fill(
        "{hour}:{minute} {half}",
        &[
            ("hour", &hour.to_string()),
            ("minute", &format!("{:02}", tm.tm_min)),
            ("half", half),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_finds_zones() {
        let table = "# comment\nIN\t+2232+08822\tAsia/Kolkata\nBR\t-2332-04637\tAmerica/Sao_Paulo\tBrazil (southeast)\nXX\t+00\tNo/Where\n";
        let zones = listed(table, "BR\tBrazil\nIN\tIndia\n", |id| match id {
            "Asia/Kolkata" => Some(19_800),
            "America/Sao_Paulo" => Some(-10_800),
            _ => None,
        });
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[0].country, "India");
        assert_eq!(zones[0].offset_text(), "GMT+05:30");
        assert_eq!(zones[1].offset_text(), "GMT-03:00");
        let ids = |typed| found(&zones, typed).iter().map(|zone| zone.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("sao p"), ["America/Sao_Paulo"]);
        assert_eq!(ids(" INDIA "), ["Asia/Kolkata"]);
        assert_eq!(ids("+05:30"), ["Asia/Kolkata"]);
        assert_eq!(ids("").len(), 2);
        assert!(ids("zzz").is_empty());
    }

    #[test]
    fn reads_the_systems_zones() {
        let zones = zones();
        if zones.len() == 1 {
            return; // No tz database here.
        }
        assert!(zones.len() > 400);
        for id in ["Asia/Kathmandu", "America/Bogota", "Africa/Lagos", "Europe/Oslo", "UTC"] {
            assert!(zones.iter().any(|zone| zone.id == id), "{id}");
        }
    }

    #[test]
    fn reads_typed_times() {
        assert!(with_time("17:45").is_some());
        assert!(with_time("7.05").is_some());
        assert!(with_time("24:00").is_none());
        assert!(with_date("2026-10-22").is_some());
        assert!(with_date("2026-02-30").is_none());
        assert!(with_date("22-10-2026").is_none());
        let mut tm = now();
        tm.tm_hour = 0;
        tm.tm_min = 5;
        assert_eq!(time_text(&tm, false), "12:05 AM");
        assert_eq!(time_text(&tm, true), "00:05");
        assert_eq!(city("Europe/Rome"), "Rome");
        assert_eq!(city("America/Argentina/Buenos_Aires"), "Buenos Aires");
    }
}
