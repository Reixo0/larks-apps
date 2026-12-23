//! The Battery page, the level and what the battery is doing, and Battery
//! information, how worn it is. Everything comes from UPower as a fresh `battery::State`; nothing
//! here changes the phone.

use larks_look::words::{fill, tr};
use std::time::Duration;

use larks_look_gpui::{Icon, dp, say};
use gpui::{Context, Div, SharedString, div, prelude::*};

use super::phone::GAUGE_PAD;
use super::{Layer, Settings};
use crate::battery::{Battery, Charge};
use crate::catalog::Section;

impl Settings {
    /// The battery and whether a charger is in, or what stands on a page
    /// about it without one; nothing before it is read.
    fn read_battery(&self) -> Result<(&Battery, bool), Vec<Div>> {
        let power = &self.power;
        if !power.read {
            return Err(Vec::new());
        }
        let Some(state) = &power.state else {
            return Err(vec![self.missing(
                Icon::Battery,
                "Battery is not available",
                "UPower, which reads the battery, does not run on this phone",
            )]);
        };
        match &state.battery {
            Some(battery) => Ok((battery, state.plugged)),
            None => Err(vec![self.missing(
                Icon::Battery,
                "No battery",
                "This device runs on its charger",
            )]),
        }
    }

    /// The Battery page: the level over its bar and what the battery is
    /// doing, then the settings.
    pub(super) fn battery_page(
        &self,
        sections: &'static [Section],
        layer: Layer,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let (battery, plugged) = match self.read_battery() {
            Ok(read) => read,
            Err(said) => return said,
        };
        let level = battery.level.round();
        let mut parts = vec![
            self.gauge(
                level.to_string(),
                "%",
                battery.counted.map(|milli| format!("{milli} mAh")),
                level as f32 / 100.0,
            )
            .child(div().px(dp(GAUGE_PAD)).child(say(doing(battery, plugged)))),
        ];
        parts.extend(self.sections(sections, false, layer, cx));
        parts.push(self.footer("Remaining battery life is approximate and may change based on usage"));
        parts
    }

    /// The Battery information page: what the battery says of itself.
    pub(super) fn battery_info_page(&self) -> Vec<Div> {
        let battery = match self.read_battery() {
            Ok((battery, _)) => battery,
            Err(said) => return said,
        };
        let mut details: Vec<(&str, String)> = Vec::new();
        if let Some(technology) = battery.technology {
            details.push(("Technology", technology.to_owned()));
        }
        if let Some(health) = battery.health {
            details.push(("Health", percent(health)));
        }
        if let Some(celsius) = battery.temperature {
            details.push(("Temperature", format!("{celsius:.1} °C")));
        }
        if battery.volts > 0.0 {
            details.push(("Voltage", format!("{:.2} V", battery.volts)));
        }
        if battery.design > 0.0 {
            details.push(("Design capacity", format!("{:.1} Wh", battery.design)));
        }
        details.push(("Maximum capacity", format!("{:.1} Wh", battery.full)));
        if let Some(cycles) = battery.cycles {
            details.push(("Charge cycles", cycles.to_string()));
        }
        if battery.power > 0.0 {
            let title = match battery.charge {
                Charge::Charging => "Charging at",
                _ => "Using",
            };
            details.push((title, format!("{:.2} W", battery.power)));
        }
        vec![self.rows_island(details.into_iter(), |(title, value), ends| {
            self.row(title, None, title, Some(value.into()), ends)
        })]
    }

    /// Battery's line under its title on the home screen.
    pub(super) fn battery_summary(&self) -> Option<SharedString> {
        let power = &self.power;
        if !power.read {
            return None;
        }
        let Some(state) = &power.state else {
            return Some("Not available".into());
        };
        let Some(battery) = &state.battery else {
            return Some("No battery".into());
        };
        Some(
            format!(
                "{} · {}",
                percent(battery.level),
                doing(battery, state.plugged)
            )
            .into(),
        )
    }
}

fn percent(level: f64) -> String {
    format!("{}%", level.round())
}

/// What the battery is doing, and for how long, as one line.
fn doing(battery: &Battery, plugged: bool) -> String {
    match (battery.charge, battery.until) {
        (Charge::Charging, Some(until)) => {
            fill("Charging · full in {time}", &[("time", &lasting(until))])
        }
        (Charge::Charging, None) => tr("Charging").to_owned(),
        (Charge::Full, _) if plugged => tr("Fully charged").to_owned(),
        (Charge::Held, _) => tr("Plugged in, not charging").to_owned(),
        (_, Some(until)) => fill("About {time} left", &[("time", &lasting(until))]),
        (_, None) if plugged => tr("Plugged in").to_owned(),
        (_, None) => tr("On battery").to_owned(),
    }
}

/// `time` as people say it: "40 min", "2 h 15 min", "23 h", "3 days".
fn lasting(time: Duration) -> String {
    let minutes = (time.as_secs() + 30) / 60;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    match hours {
        0 => fill("{minutes} min", &[("minutes", &minutes.to_string())]),
        1..10 if minutes > 0 => fill(
            "{hours} h {minutes} min",
            &[
                ("hours", &hours.to_string()),
                ("minutes", &minutes.to_string()),
            ],
        ),
        1..48 => fill("{hours} h", &[("hours", &hours.to_string())]),
        _ => fill("{days} days", &[("days", &((hours + 12) / 24).to_string())]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_long() {
        let minutes = |minutes: u64| lasting(Duration::from_secs(minutes * 60));
        assert_eq!(minutes(40), "40 min");
        assert_eq!(minutes(135), "2 h 15 min");
        assert_eq!(minutes(120), "2 h");
        assert_eq!(minutes(23 * 60 + 31), "23 h");
        assert_eq!(minutes(72 * 60), "3 days");
    }
}
