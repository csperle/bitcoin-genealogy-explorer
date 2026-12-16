use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};

const DATE_FORMAT: &str = "%d.%m.%Y";
const TIME_FORMAT: &str = "%H:%M";

pub(crate) struct DisplayTimeZone {
    zone: TimeZone,
    label: String,
}

impl DisplayTimeZone {
    pub(crate) fn system() -> Self {
        TimeZone::try_system().map_or_else(
            |_| Self {
                zone: TimeZone::UTC,
                label: "UTC (Ersatz)".to_owned(),
            },
            Self::from_zone,
        )
    }

    #[cfg(test)]
    pub(super) fn named(name: &str) -> Self {
        Self::from_zone(TimeZone::get(name).expect("test time zone must be available"))
    }

    fn from_zone(zone: TimeZone) -> Self {
        let label = zone.iana_name().map_or_else(
            || {
                let now = Timestamp::now().to_zoned_datetime(zone.clone());
                format!("Lokal (aktuell UTC{})", now.strftime("%:z"))
            },
            str::to_owned,
        );
        Self { zone, label }
    }

    pub(super) fn label(&self) -> &str {
        &self.label
    }

    pub(super) fn date(&self, seconds: u32) -> String {
        self.local_time(seconds).strftime(DATE_FORMAT).to_string()
    }

    pub(super) fn date_and_time(&self, seconds: u32) -> (String, String) {
        let local = self.local_time(seconds);
        (
            local.strftime(DATE_FORMAT).to_string(),
            local.strftime(TIME_FORMAT).to_string(),
        )
    }

    fn local_time(&self, seconds: u32) -> ZonedDateTime {
        let timestamp = Timestamp::from_second(i64::from(seconds))
            .expect("every u32 Unix timestamp has a date");
        timestamp.to_zoned_datetime(self.zone.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_offset_at_the_block_timestamp() {
        let zone = DisplayTimeZone::named("Europe/Zurich");
        for (seconds, expected) in [(1_704_067_200, "01:00"), (1_719_792_000, "02:00")] {
            assert_eq!(zone.date_and_time(seconds).1, expected);
        }
    }
}
