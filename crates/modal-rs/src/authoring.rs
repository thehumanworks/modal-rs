//! Typed authoring metadata for future app and function definition APIs.
//!
//! These value objects intentionally stop short of Python-style decorator helpers.
//! They model only the stable, proto-backed authoring metadata that `modal-rs`
//! can support today without inventing a full Rust code-packaging story.

use std::time::Duration;

use crate::api;
use crate::error::{Error, Result};

const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
const MIN_RETRY_MAX_DELAY: Duration = Duration::from_secs(1);
const DEFAULT_RETRY_INITIAL_DELAY: Duration = Duration::from_secs(1);
const DEFAULT_RETRY_MAX_DELAY: Duration = Duration::from_secs(60);
const DEFAULT_RETRY_BACKOFF_COEFFICIENT: f32 = 2.0;

/// A schedule attached to authored work.
#[derive(Debug, Clone, PartialEq)]
pub enum Schedule {
    Cron(Cron),
    Period(Period),
}

impl Schedule {
    /// Validate the schedule contents.
    pub fn validate(&self) -> Result<()> {
        match self {
            Schedule::Cron(cron) => cron.validate(),
            Schedule::Period(period) => period.validate(),
        }
    }
}

impl From<Cron> for Schedule {
    fn from(value: Cron) -> Self {
        Self::Cron(value)
    }
}

impl From<Period> for Schedule {
    fn from(value: Period) -> Self {
        Self::Period(value)
    }
}

impl TryFrom<&Schedule> for api::Schedule {
    type Error = Error;

    fn try_from(value: &Schedule) -> Result<Self> {
        value.validate()?;

        Ok(match value {
            Schedule::Cron(cron) => Self {
                schedule_oneof: Some(api::schedule::ScheduleOneof::Cron(cron.try_into()?)),
            },
            Schedule::Period(period) => Self {
                schedule_oneof: Some(api::schedule::ScheduleOneof::Period(period.try_into()?)),
            },
        })
    }
}

impl TryFrom<&api::Schedule> for Schedule {
    type Error = Error;

    fn try_from(value: &api::Schedule) -> Result<Self> {
        match value.schedule_oneof.as_ref() {
            Some(api::schedule::ScheduleOneof::Cron(cron)) => Ok(Self::Cron(cron.try_into()?)),
            Some(api::schedule::ScheduleOneof::Period(period)) => {
                Ok(Self::Period(period.try_into()?))
            }
            None => Err(Error::Invalid(
                "schedule must contain either cron or period configuration".to_string(),
            )),
        }
    }
}

/// A cron-style schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    cron_string: String,
    timezone: Option<String>,
}

impl Cron {
    /// Create a cron schedule from a cron expression.
    pub fn new(cron_string: impl Into<String>) -> Self {
        Self {
            cron_string: cron_string.into(),
            timezone: None,
        }
    }

    /// Set the schedule timezone.
    pub fn with_timezone(mut self, timezone: impl Into<String>) -> Self {
        self.timezone = Some(timezone.into());
        self
    }

    /// The cron expression.
    pub fn cron_string(&self) -> &str {
        &self.cron_string
    }

    /// The timezone, when explicitly configured.
    pub fn timezone(&self) -> Option<&str> {
        self.timezone.as_deref()
    }

    /// Validate the cron schedule.
    pub fn validate(&self) -> Result<()> {
        validate_non_empty("cron string", &self.cron_string)?;
        if let Some(timezone) = self.timezone.as_deref() {
            validate_non_empty("timezone", timezone)?;
        }
        Ok(())
    }
}

impl TryFrom<&Cron> for api::schedule::Cron {
    type Error = Error;

    fn try_from(value: &Cron) -> Result<Self> {
        value.validate()?;

        Ok(Self {
            cron_string: value.cron_string.clone(),
            timezone: value.timezone.clone().unwrap_or_default(),
        })
    }
}

impl TryFrom<&api::schedule::Cron> for Cron {
    type Error = Error;

    fn try_from(value: &api::schedule::Cron) -> Result<Self> {
        let cron = Self {
            cron_string: value.cron_string.clone(),
            timezone: optional_trimmed(&value.timezone),
        };
        cron.validate()?;
        Ok(cron)
    }
}

/// A calendar-like interval schedule.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Period {
    years: u32,
    months: u32,
    weeks: u32,
    days: u32,
    hours: u32,
    minutes: u32,
    seconds: f32,
}

impl Period {
    /// Create an empty period schedule. At least one component must be set before validation.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the number of years.
    pub fn with_years(mut self, years: u32) -> Self {
        self.years = years;
        self
    }

    /// Set the number of months.
    pub fn with_months(mut self, months: u32) -> Self {
        self.months = months;
        self
    }

    /// Set the number of weeks.
    pub fn with_weeks(mut self, weeks: u32) -> Self {
        self.weeks = weeks;
        self
    }

    /// Set the number of days.
    pub fn with_days(mut self, days: u32) -> Self {
        self.days = days;
        self
    }

    /// Set the number of hours.
    pub fn with_hours(mut self, hours: u32) -> Self {
        self.hours = hours;
        self
    }

    /// Set the number of minutes.
    pub fn with_minutes(mut self, minutes: u32) -> Self {
        self.minutes = minutes;
        self
    }

    /// Set the number of seconds.
    pub fn with_seconds(mut self, seconds: f32) -> Self {
        self.seconds = seconds;
        self
    }

    /// The year component.
    pub fn years(&self) -> u32 {
        self.years
    }

    /// The month component.
    pub fn months(&self) -> u32 {
        self.months
    }

    /// The week component.
    pub fn weeks(&self) -> u32 {
        self.weeks
    }

    /// The day component.
    pub fn days(&self) -> u32 {
        self.days
    }

    /// The hour component.
    pub fn hours(&self) -> u32 {
        self.hours
    }

    /// The minute component.
    pub fn minutes(&self) -> u32 {
        self.minutes
    }

    /// The second component.
    pub fn seconds(&self) -> f32 {
        self.seconds
    }

    /// Validate the period schedule.
    pub fn validate(&self) -> Result<()> {
        if !self.seconds.is_finite() || self.seconds < 0.0 {
            return Err(Error::Invalid(
                "period seconds must be a finite non-negative number".to_string(),
            ));
        }

        let is_zero = self.years == 0
            && self.months == 0
            && self.weeks == 0
            && self.days == 0
            && self.hours == 0
            && self.minutes == 0
            && self.seconds == 0.0;

        if is_zero {
            return Err(Error::Invalid(
                "period must include at least one non-zero component".to_string(),
            ));
        }

        Ok(())
    }
}

impl TryFrom<&Period> for api::schedule::Period {
    type Error = Error;

    fn try_from(value: &Period) -> Result<Self> {
        value.validate()?;

        Ok(Self {
            years: u32_to_i32("years", value.years)?,
            months: u32_to_i32("months", value.months)?,
            weeks: u32_to_i32("weeks", value.weeks)?,
            days: u32_to_i32("days", value.days)?,
            hours: u32_to_i32("hours", value.hours)?,
            minutes: u32_to_i32("minutes", value.minutes)?,
            seconds: value.seconds,
        })
    }
}

impl TryFrom<&api::schedule::Period> for Period {
    type Error = Error;

    fn try_from(value: &api::schedule::Period) -> Result<Self> {
        let period = Self {
            years: i32_to_u32("years", value.years)?,
            months: i32_to_u32("months", value.months)?,
            weeks: i32_to_u32("weeks", value.weeks)?,
            days: i32_to_u32("days", value.days)?,
            hours: i32_to_u32("hours", value.hours)?,
            minutes: i32_to_u32("minutes", value.minutes)?,
            seconds: value.seconds,
        };
        period.validate()?;
        Ok(period)
    }
}

/// Retry policy metadata for authored work.
#[derive(Debug, Clone, PartialEq)]
pub struct Retries {
    max_retries: u32,
    backoff_coefficient: f32,
    initial_delay: Duration,
    max_delay: Duration,
}

impl Retries {
    /// Create a retry policy using Modal's current default delay settings.
    pub fn new(max_retries: u32) -> Self {
        Self {
            max_retries,
            backoff_coefficient: DEFAULT_RETRY_BACKOFF_COEFFICIENT,
            initial_delay: DEFAULT_RETRY_INITIAL_DELAY,
            max_delay: DEFAULT_RETRY_MAX_DELAY,
        }
    }

    /// Set the backoff coefficient.
    pub fn with_backoff_coefficient(mut self, backoff_coefficient: f32) -> Self {
        self.backoff_coefficient = backoff_coefficient;
        self
    }

    /// Set the initial retry delay.
    pub fn with_initial_delay(mut self, initial_delay: Duration) -> Self {
        self.initial_delay = initial_delay;
        self
    }

    /// Set the maximum retry delay.
    pub fn with_max_delay(mut self, max_delay: Duration) -> Self {
        self.max_delay = max_delay;
        self
    }

    /// The maximum retry count.
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// The retry backoff coefficient.
    pub fn backoff_coefficient(&self) -> f32 {
        self.backoff_coefficient
    }

    /// The initial retry delay.
    pub fn initial_delay(&self) -> Duration {
        self.initial_delay
    }

    /// The maximum retry delay.
    pub fn max_delay(&self) -> Duration {
        self.max_delay
    }

    /// Validate the retry policy.
    pub fn validate(&self) -> Result<()> {
        if !self.backoff_coefficient.is_finite()
            || !(1.0..=10.0).contains(&self.backoff_coefficient)
        {
            return Err(Error::Invalid(
                "backoff_coefficient must be between 1.0 and 10.0".to_string(),
            ));
        }

        if self.initial_delay > MAX_RETRY_DELAY {
            return Err(Error::Invalid(
                "initial_delay must be between 0s and 60s".to_string(),
            ));
        }

        if self.max_delay < MIN_RETRY_MAX_DELAY || self.max_delay > MAX_RETRY_DELAY {
            return Err(Error::Invalid(
                "max_delay must be between 1s and 60s".to_string(),
            ));
        }

        validate_millisecond_precision("initial_delay", self.initial_delay)?;
        validate_millisecond_precision("max_delay", self.max_delay)?;

        Ok(())
    }
}

impl TryFrom<&Retries> for api::FunctionRetryPolicy {
    type Error = Error;

    fn try_from(value: &Retries) -> Result<Self> {
        value.validate()?;

        Ok(Self {
            backoff_coefficient: value.backoff_coefficient,
            initial_delay_ms: duration_to_millis("initial_delay", value.initial_delay)?,
            max_delay_ms: duration_to_millis("max_delay", value.max_delay)?,
            retries: value.max_retries,
        })
    }
}

impl TryFrom<&api::FunctionRetryPolicy> for Retries {
    type Error = Error;

    fn try_from(value: &api::FunctionRetryPolicy) -> Result<Self> {
        let retries = Self {
            max_retries: value.retries,
            backoff_coefficient: value.backoff_coefficient,
            initial_delay: Duration::from_millis(value.initial_delay_ms.into()),
            max_delay: Duration::from_millis(value.max_delay_ms.into()),
        };
        retries.validate()?;
        Ok(retries)
    }
}

/// Stable scheduler-placement metadata for authored work.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchedulerPlacement {
    regions: Vec<String>,
    nonpreemptible: bool,
}

impl SchedulerPlacement {
    /// Create an unconstrained scheduler placement.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a region preference.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.regions.push(region.into());
        self
    }

    /// Replace the configured regions.
    pub fn with_regions<I, S>(mut self, regions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.regions = regions.into_iter().map(Into::into).collect();
        self
    }

    /// Set nonpreemptible placement behavior.
    pub fn with_nonpreemptible(mut self, nonpreemptible: bool) -> Self {
        self.nonpreemptible = nonpreemptible;
        self
    }

    /// Prefer nonpreemptible capacity.
    pub fn nonpreemptible(mut self) -> Self {
        self.nonpreemptible = true;
        self
    }

    /// The configured regions.
    pub fn regions(&self) -> &[String] {
        &self.regions
    }

    /// Whether nonpreemptible placement is required.
    pub fn is_nonpreemptible(&self) -> bool {
        self.nonpreemptible
    }

    /// Validate the placement metadata.
    pub fn validate(&self) -> Result<()> {
        for region in &self.regions {
            validate_non_empty("region", region)?;
        }
        Ok(())
    }
}

impl TryFrom<&SchedulerPlacement> for api::SchedulerPlacement {
    type Error = Error;

    #[allow(deprecated)]
    fn try_from(value: &SchedulerPlacement) -> Result<Self> {
        value.validate()?;

        Ok(Self {
            regions: value.regions.clone(),
            zone: None,
            lifecycle: None,
            instance_types: Vec::new(),
            nonpreemptible: value.nonpreemptible,
        })
    }
}

impl TryFrom<&api::SchedulerPlacement> for SchedulerPlacement {
    type Error = Error;

    #[allow(deprecated)]
    fn try_from(value: &api::SchedulerPlacement) -> Result<Self> {
        if optional_trimmed_optional(value.zone.as_deref()).is_some()
            || optional_trimmed_optional(value.lifecycle.as_deref()).is_some()
            || !value.instance_types.is_empty()
        {
            return Err(Error::Invalid(
                "deprecated scheduler placement fields are not part of the stable Rust API"
                    .to_string(),
            ));
        }

        let placement = Self {
            regions: value.regions.clone(),
            nonpreemptible: value.nonpreemptible,
        };
        placement.validate()?;
        Ok(placement)
    }
}

fn validate_non_empty(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(())
    }
}

fn optional_trimmed(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn optional_trimmed_optional(value: Option<&str>) -> Option<String> {
    value.and_then(optional_trimmed)
}

fn validate_millisecond_precision(label: &str, duration: Duration) -> Result<()> {
    if !duration.subsec_nanos().is_multiple_of(1_000_000) {
        return Err(Error::Invalid(format!(
            "{label} must use whole-millisecond precision"
        )));
    }

    Ok(())
}

fn duration_to_millis(label: &str, duration: Duration) -> Result<u32> {
    u32::try_from(duration.as_millis())
        .map_err(|_| Error::Invalid(format!("{label} exceeds the supported protobuf range")))
}

fn u32_to_i32(label: &str, value: u32) -> Result<i32> {
    i32::try_from(value)
        .map_err(|_| Error::Invalid(format!("{label} exceeds the supported protobuf range")))
}

fn i32_to_u32(label: &str, value: i32) -> Result<u32> {
    u32::try_from(value).map_err(|_| Error::Invalid(format!("{label} cannot be negative in Rust")))
}

#[cfg(test)]
mod tests {
    #![allow(deprecated)]

    use std::time::Duration;

    use super::{Cron, Period, Retries, Schedule, SchedulerPlacement};
    use crate::api;
    use crate::error::Error;

    #[test]
    fn cron_round_trips_through_proto() {
        let schedule = Schedule::from(Cron::new("0 6 * * *").with_timezone("UTC"));

        let proto = api::Schedule::try_from(&schedule).unwrap();
        let roundtrip = Schedule::try_from(&proto).unwrap();

        assert_eq!(roundtrip, schedule);
    }

    #[test]
    fn cron_requires_non_empty_expression() {
        let err = Cron::new("   ").validate().unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn period_requires_non_zero_component() {
        let err = Period::new().validate().unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn period_maps_to_proto_fields() {
        let period = Period::new()
            .with_days(1)
            .with_minutes(15)
            .with_seconds(0.5);
        let schedule = Schedule::from(period.clone());

        let proto = api::Schedule::try_from(&schedule).unwrap();
        let roundtrip = Schedule::try_from(&proto).unwrap();

        assert_eq!(roundtrip, schedule);
    }

    #[test]
    fn retries_use_duration_and_round_trip() {
        let retries = Retries::new(4)
            .with_backoff_coefficient(1.5)
            .with_initial_delay(Duration::from_secs(3))
            .with_max_delay(Duration::from_secs(30));

        let proto = api::FunctionRetryPolicy::try_from(&retries).unwrap();
        assert_eq!(proto.retries, 4);
        assert_eq!(proto.backoff_coefficient, 1.5);
        assert_eq!(proto.initial_delay_ms, 3_000);
        assert_eq!(proto.max_delay_ms, 30_000);

        let roundtrip = Retries::try_from(&proto).unwrap();
        assert_eq!(roundtrip, retries);
    }

    #[test]
    fn retries_enforce_documented_bounds() {
        let err = Retries::new(1)
            .with_backoff_coefficient(0.5)
            .validate()
            .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));

        let err = Retries::new(1)
            .with_initial_delay(Duration::from_secs(61))
            .validate()
            .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));

        let err = Retries::new(1)
            .with_max_delay(Duration::from_millis(500))
            .validate()
            .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn retries_require_whole_millisecond_precision() {
        let err = Retries::new(1)
            .with_initial_delay(Duration::from_nanos(1_000_001))
            .validate()
            .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
        assert!(format!("{err}").contains("whole-millisecond"));

        let err = Retries::new(1)
            .with_max_delay(Duration::from_secs(1) + Duration::from_nanos(1))
            .validate()
            .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
        assert!(format!("{err}").contains("whole-millisecond"));
    }

    #[test]
    fn scheduler_placement_maps_stable_fields() {
        let placement = SchedulerPlacement::new()
            .with_regions(["us-east-1", "us-west-2"])
            .nonpreemptible();

        let proto = api::SchedulerPlacement::try_from(&placement).unwrap();
        assert_eq!(proto.regions, vec!["us-east-1", "us-west-2"]);
        assert!(proto.nonpreemptible);
        assert_eq!(proto.zone, None);
        assert!(proto.instance_types.is_empty());

        let roundtrip = SchedulerPlacement::try_from(&proto).unwrap();
        assert_eq!(roundtrip, placement);
    }

    #[test]
    fn scheduler_placement_rejects_deprecated_proto_fields() {
        let err = SchedulerPlacement::try_from(&api::SchedulerPlacement {
            regions: vec!["us-east-1".to_string()],
            zone: Some("zone-a".to_string()),
            lifecycle: None,
            instance_types: Vec::new(),
            nonpreemptible: false,
        })
        .unwrap_err();

        assert!(matches!(err, Error::Invalid(_)));
    }
}
