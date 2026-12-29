use jiff::civil::Date;

use crate::error::{CliError, CliResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Monthly { year: i16, month: i8 },
    Quarterly { year: i16, quarter: u8 },
}

impl Period {
    pub fn parse(raw: &str) -> CliResult<Self> {
        let trimmed = raw.trim();
        let (year_str, rest) = trimmed.split_once('-').ok_or_else(|| {
            CliError::Validation(format!(
                "invalid period '{raw}' (expected YYYY-MM or YYYY-Q#)"
            ))
        })?;
        if year_str.len() != 4 || !year_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err(CliError::Validation(format!(
                "invalid period year in '{raw}' (expected YYYY-MM or YYYY-Q#)"
            )));
        }
        let year: i16 = year_str.parse().map_err(|_| {
            CliError::Validation(format!("invalid period year in '{raw}'"))
        })?;
        if !(1900..=9999).contains(&year) {
            return Err(CliError::Validation(format!(
                "period year out of range in '{raw}'"
            )));
        }

        if let Some(q_str) = rest.strip_prefix('Q').or_else(|| rest.strip_prefix('q')) {
            let quarter: u8 = q_str.parse().map_err(|_| {
                CliError::Validation(format!(
                    "invalid quarter in '{raw}' (expected YYYY-Q1..YYYY-Q4)"
                ))
            })?;
            if !(1..=4).contains(&quarter) {
                return Err(CliError::Validation(format!(
                    "quarter out of range in '{raw}' (expected 1..=4)"
                )));
            }
            return Ok(Self::Quarterly { year, quarter });
        }

        if rest.len() == 2 && rest.bytes().all(|b| b.is_ascii_digit()) {
            let month: i8 = rest.parse().map_err(|_| {
                CliError::Validation(format!("invalid month in '{raw}' (expected 01..=12)"))
            })?;
            if !(1..=12).contains(&month) {
                return Err(CliError::Validation(format!(
                    "month out of range in '{raw}' (expected 01..=12)"
                )));
            }
            return Ok(Self::Monthly { year, month });
        }

        Err(CliError::Validation(format!(
            "invalid period '{raw}' (expected YYYY-MM or YYYY-Q#)"
        )))
    }

    pub fn monthly_from_date(date: Date) -> Self {
        Self::Monthly {
            year: date.year(),
            month: date.month(),
        }
    }

    pub fn quarterly_from_date(date: Date) -> Self {
        let quarter = ((date.month() - 1) / 3 + 1) as u8;
        Self::Quarterly {
            year: date.year(),
            quarter,
        }
    }

    pub fn key(self) -> String {
        match self {
            Self::Monthly { year, month } => format!("{year:04}-{month:02}"),
            Self::Quarterly { year, quarter } => format!("{year:04}-Q{quarter}"),
        }
    }

    pub fn date_range(self) -> CliResult<(Date, Date)> {
        match self {
            Self::Monthly { year, month } => {
                let start = Date::new(year, month, 1)
                    .map_err(|e| CliError::Validation(format!("invalid period start: {e}")))?;
                let end = Date::new(year, month, start.days_in_month())
                    .map_err(|e| CliError::Validation(format!("invalid period end: {e}")))?;
                Ok((start, end))
            }
            Self::Quarterly { year, quarter } => {
                let start_month = ((quarter - 1) * 3 + 1) as i8;
                let end_month = start_month + 2;
                let start = Date::new(year, start_month, 1)
                    .map_err(|e| CliError::Validation(format!("invalid quarter start: {e}")))?;
                let end_probe = Date::new(year, end_month, 1)
                    .map_err(|e| CliError::Validation(format!("invalid quarter end: {e}")))?;
                let end = Date::new(year, end_month, end_probe.days_in_month())
                    .map_err(|e| CliError::Validation(format!("invalid quarter end: {e}")))?;
                Ok((start, end))
            }
        }
    }

    pub fn expand_template(self, template: &str) -> String {
        let key = self.key();
        match self {
            Self::Monthly { year, month } => {
                let month_de = german_month_name(month);
                let quarter = (month - 1) / 3 + 1;
                template
                    .replace("{Monat}", month_de)
                    .replace("{Jahr}", &format!("{year:04}"))
                    .replace("{Quartal}", &format!("Q{quarter}"))
                    .replace("{Periode}", &key)
                    .replace("{period}", &key)
            }
            Self::Quarterly { year, quarter } => {
                let q_label = format!("Q{quarter}");
                template
                    .replace("{Monat}", &q_label)
                    .replace("{Jahr}", &format!("{year:04}"))
                    .replace("{Quartal}", &q_label)
                    .replace("{Periode}", &key)
                    .replace("{period}", &key)
            }
        }
    }
}

fn german_month_name(month: i8) -> &'static str {
    match month {
        1 => "Januar",
        2 => "Februar",
        3 => "März",
        4 => "April",
        5 => "Mai",
        6 => "Juni",
        7 => "Juli",
        8 => "August",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        12 => "Dezember",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn parses_monthly_and_quarterly_periods() {
        let m = Period::parse("2026-02").unwrap();
        assert_eq!(m.key(), "2026-02");
        assert_eq!(m.date_range().unwrap(), (date(2026, 2, 1), date(2026, 2, 28)));

        let leap = Period::parse("2024-02").unwrap();
        assert_eq!(
            leap.date_range().unwrap(),
            (date(2024, 2, 1), date(2024, 2, 29))
        );

        let q = Period::parse("2026-Q4").unwrap();
        assert_eq!(q.key(), "2026-Q4");
        assert_eq!(
            q.date_range().unwrap(),
            (date(2026, 10, 1), date(2026, 12, 31))
        );

        assert!(Period::parse("2026-13").is_err());
        assert!(Period::parse("2026-Q5").is_err());
        assert!(Period::parse("not-a-period").is_err());
    }

    #[test]
    fn expands_german_placeholders() {
        let m = Period::parse("2026-12").unwrap();
        assert_eq!(
            m.expand_template("Dienstleistungen {Monat} {Jahr}"),
            "Dienstleistungen Dezember 2026"
        );
        let q = Period::parse("2026-Q2").unwrap();
        assert_eq!(
            q.expand_template("Wartung {Quartal} {Jahr} ({Periode})"),
            "Wartung Q2 2026 (2026-Q2)"
        );
    }
}
