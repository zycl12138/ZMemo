use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::db::PetMicroEventDto;
use crate::window::pet_memory::CivilDate;

/// How long a clickable `"coin"` micro-event remains claimable before expiring cleanly.
pub const MICRO_EVENT_LIFETIME: Duration = Duration::from_secs(45);

const MICRO_EVENTS_JSON: &str = include_str!("../../data/pet/micro_events.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetEventFrequency {
    Off,
    Low,
    Active,
}

impl PetEventFrequency {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "off" => Self::Off,
            "active" => Self::Active,
            _ => Self::Low,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Low => "low",
            Self::Active => "active",
        }
    }

    /// Return the scheduling interval range `(min_secs, max_secs)` or `None` when disabled.
    /// - `"low"` -> `60..=90 min`
    /// - `"active"` -> `35..=55 min`
    pub fn interval_range_secs(self) -> Option<(u64, u64)> {
        match self {
            Self::Off => None,
            Self::Low => Some((60 * 60, 90 * 60)),
            Self::Active => Some((35 * 60, 55 * 60)),
        }
    }

    /// Compute the next deterministic-from-roll delay inside the configured range.
    pub fn next_delay(self, roll: u64) -> Option<Duration> {
        let (min_s, max_s) = self.interval_range_secs()?;
        let span = max_s.saturating_sub(min_s) + 1;
        Some(Duration::from_secs(min_s + (roll % span)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MicroEventDefinition {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub bubble_text: String,
    #[serde(default)]
    pub coin_reward: u32,
    #[serde(default)]
    pub month_day: Option<String>,
}

pub fn micro_event_definitions() -> &'static [MicroEventDefinition] {
    static DEFS: OnceLock<Vec<MicroEventDefinition>> = OnceLock::new();
    DEFS.get_or_init(|| {
        serde_json::from_str::<Vec<MicroEventDefinition>>(MICRO_EVENTS_JSON).unwrap_or_default()
    })
}

/// Find the date-matched holiday greeting for `date` (e.g. `10-24` -> Programmer's Day).
pub fn find_holiday_event_for_date(date: CivilDate) -> Option<&'static MicroEventDefinition> {
    let key = format!("{:02}-{:02}", date.month, date.day);
    micro_event_definitions()
        .iter()
        .find(|ev| ev.kind == "holiday" && ev.month_day.as_deref() == Some(key.as_str()))
}

/// Pick the next micro-event for the desktop pet.
///
/// Priority:
/// 1. If today matches a holiday and that holiday has not been greeted today, pick the holiday event.
/// 2. Otherwise pick among `"coin"` (only when `allow_coin == true`), `"book"`, and `"whimsy"`,
///    avoiding repeating `last_def_id`.
pub fn select_micro_event(
    today: CivilDate,
    holiday_already_shown_today: bool,
    allow_coin: bool,
    last_def_id: Option<&str>,
    roll_kind: u64,
    roll_item: u64,
) -> Option<&'static MicroEventDefinition> {
    if !holiday_already_shown_today {
        if let Some(holiday) = find_holiday_event_for_date(today) {
            return Some(holiday);
        }
    }

    let defs = micro_event_definitions();
    let target_kind = if allow_coin {
        match roll_kind % 10 {
            0..=3 => "coin",
            4..=6 => "book",
            _ => "whimsy",
        }
    } else if (roll_kind & 1) == 0 {
        "book"
    } else {
        "whimsy"
    };

    let mut pool: Vec<&'static MicroEventDefinition> =
        defs.iter().filter(|d| d.kind == target_kind).collect();
    if pool.is_empty() {
        pool = defs
            .iter()
            .filter(|d| d.kind != "holiday" && (allow_coin || d.kind != "coin"))
            .collect();
    }
    if pool.is_empty() {
        return None;
    }

    if pool.len() > 1 {
        if let Some(prev) = last_def_id {
            let filtered: Vec<&'static MicroEventDefinition> =
                pool.iter().copied().filter(|d| d.id != prev).collect();
            if !filtered.is_empty() {
                let idx = (roll_item as usize) % filtered.len();
                return Some(filtered[idx]);
            }
        }
    }

    let idx = (roll_item as usize) % pool.len();
    Some(pool[idx])
}

/// Build an active clickable runtime DTO from a micro-event definition using a unique instance ID
/// so every spawned `"coin"` event can be claimed at most once.
pub fn instantiate_micro_event_dto(def: &MicroEventDefinition) -> PetMicroEventDto {
    PetMicroEventDto {
        id: format!("{}-{}", def.id, ulid::Ulid::new()),
        kind: def.kind.clone(),
        title: def.title.clone(),
        bubble_text: def.bubble_text.clone(),
        coin_reward: def.coin_reward,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro_events_json_loads_all_required_kinds_and_holidays() {
        let defs = micro_event_definitions();
        let coins: Vec<_> = defs.iter().filter(|d| d.kind == "coin").collect();
        let books: Vec<_> = defs.iter().filter(|d| d.kind == "book").collect();
        let whimsies: Vec<_> = defs.iter().filter(|d| d.kind == "whimsy").collect();
        let holidays: Vec<_> = defs.iter().filter(|d| d.kind == "holiday").collect();

        assert!(coins.len() >= 3, "need at least 3 coin events");
        assert!(books.len() >= 3, "need at least 3 book events");
        assert!(whimsies.len() >= 4, "need at least 4 whimsy events");
        assert!(holidays.len() >= 5, "need at least 5 holiday events");

        for c in &coins {
            assert!(
                (8..=18).contains(&c.coin_reward),
                "coin reward for {} must be in 8..=18, got {}",
                c.id,
                c.coin_reward
            );
        }

        for (m, d) in [(1, 1), (2, 14), (6, 1), (10, 24), (12, 25)] {
            let date = CivilDate::new(2026, m, d).expect("valid date");
            let found = find_holiday_event_for_date(date);
            assert!(found.is_some(), "missing holiday event for {:02}-{:02}", m, d);
        }
        assert!(
            find_holiday_event_for_date(CivilDate::new(2026, 7, 13).unwrap()).is_none(),
            "non-holiday date should not match holiday event"
        );
    }

    #[test]
    fn event_frequency_intervals_match_contract() {
        assert_eq!(PetEventFrequency::parse("off"), PetEventFrequency::Off);
        assert_eq!(PetEventFrequency::parse("low"), PetEventFrequency::Low);
        assert_eq!(PetEventFrequency::parse("active"), PetEventFrequency::Active);
        assert_eq!(PetEventFrequency::parse("unknown"), PetEventFrequency::Low);

        assert_eq!(PetEventFrequency::Off.next_delay(42), None);

        for roll in [0u64, 1, 7, 999, 123456] {
            let low = PetEventFrequency::Low.next_delay(roll).unwrap();
            assert!(
                low >= Duration::from_secs(60 * 60) && low <= Duration::from_secs(90 * 60),
                "low interval must be 60..=90 min, got {:?}",
                low
            );
            let active = PetEventFrequency::Active.next_delay(roll).unwrap();
            assert!(
                active >= Duration::from_secs(35 * 60) && active <= Duration::from_secs(55 * 60),
                "active interval must be 35..=55 min, got {:?}",
                active
            );
        }
    }

    #[test]
    fn selection_prefers_unshown_holiday_once_then_rotates_non_holiday_events() {
        let programmers_day = CivilDate::new(2026, 10, 24).unwrap();
        let first = select_micro_event(programmers_day, false, true, None, 0, 0).expect("holiday");
        assert_eq!(first.kind, "holiday");
        assert_eq!(first.month_day.as_deref(), Some("10-24"));

        // After holiday already greeted today, select normal coin/book/whimsy
        let coin = select_micro_event(programmers_day, true, true, None, 0, 0).expect("coin");
        assert_eq!(coin.kind, "coin");
        let next_coin =
            select_micro_event(programmers_day, true, true, Some(&coin.id), 1, 0).expect("next coin");
        assert_eq!(next_coin.kind, "coin");
        assert_ne!(next_coin.id, coin.id, "should avoid repeating previous event id");

        let book = select_micro_event(programmers_day, true, true, None, 5, 0).expect("book");
        assert_eq!(book.kind, "book");

        let whimsy = select_micro_event(programmers_day, true, true, None, 8, 0).expect("whimsy");
        assert_eq!(whimsy.kind, "whimsy");

        // When pet_rpg_enabled == false (`allow_coin = false`), NEVER pick coin events while keeping book/whimsy/holiday
        let normal_day = CivilDate::new(2026, 7, 13).unwrap();
        for roll in 0..30_u64 {
            let picked =
                select_micro_event(normal_day, true, false, None, roll, roll).expect("non-coin");
            assert_ne!(picked.kind, "coin", "coin events must be filtered out when RPG is disabled");
            assert!(matches!(picked.kind.as_str(), "book" | "whimsy"));
        }
        let holiday_no_rpg =
            select_micro_event(programmers_day, false, false, None, 0, 0).expect("holiday no rpg");
        assert_eq!(holiday_no_rpg.kind, "holiday");

        // Instantiated DTO uses camelCase JSON fields matching frontend contract
        let dto = instantiate_micro_event_dto(coin);
        let val = serde_json::to_value(&dto).expect("serialize PetMicroEventDto");
        assert!(val["id"].as_str().unwrap().starts_with(&coin.id));
        assert_eq!(val["kind"], "coin");
        assert_eq!(val["title"], coin.title);
        assert_eq!(val["bubbleText"], coin.bubble_text);
        assert_eq!(val["coinReward"], coin.coin_reward);
    }
}
