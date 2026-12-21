use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub const MAX_POSTCARDS: usize = 100;
pub const EXPEDITION_MIN_HUNGER: i32 = 25;

const EXPEDITIONS_JSON: &str = include_str!("../../data/pet/expeditions.json");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpeditionStoryDto {
    pub title: String,
    pub story: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpeditionRouteDto {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub duration_minutes: u32,
    pub energy_cost: i32,
    pub min_coins: i64,
    pub max_coins: i64,
    pub description: String,
    #[serde(default)]
    pub stories: Vec<ExpeditionStoryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpeditionRouteSummaryDto {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub duration_minutes: u32,
    pub energy_cost: i32,
    pub min_coins: i64,
    pub max_coins: i64,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpeditionRoutesDto {
    pub routes: Vec<ExpeditionRouteSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveExpeditionDto {
    pub route_id: String,
    pub route_name: String,
    pub icon: String,
    pub duration_minutes: u32,
    pub started_at_ms: i64,
    pub ends_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PetPostcardDto {
    pub id: String,
    pub route_id: String,
    pub route_name: String,
    pub title: String,
    pub story: String,
    pub icon: String,
    pub coins_earned: i64,
    #[serde(default)]
    pub bonus_item_id: Option<String>,
    #[serde(default)]
    pub bonus_item_name: Option<String>,
    pub created_at_ms: i64,
}

pub fn expedition_routes() -> &'static [ExpeditionRouteDto] {
    static ROUTES: OnceLock<Vec<ExpeditionRouteDto>> = OnceLock::new();
    ROUTES.get_or_init(|| {
        serde_json::from_str::<Vec<ExpeditionRouteDto>>(EXPEDITIONS_JSON).unwrap_or_default()
    })
}

pub fn find_expedition_route(route_id: &str) -> Option<&'static ExpeditionRouteDto> {
    let trimmed = route_id.trim();
    expedition_routes().iter().find(|r| r.id == trimmed)
}

pub fn get_expedition_routes() -> ExpeditionRoutesDto {
    let routes = expedition_routes()
        .iter()
        .map(|r| ExpeditionRouteSummaryDto {
            id: r.id.clone(),
            name: r.name.clone(),
            icon: r.icon.clone(),
            duration_minutes: r.duration_minutes,
            energy_cost: r.energy_cost,
            min_coins: r.min_coins,
            max_coins: r.max_coins,
            description: r.description.clone(),
        })
        .collect();
    ExpeditionRoutesDto { routes }
}

pub fn pick_story_for_route<'a>(
    route: Option<&'a ExpeditionRouteDto>,
    roll: u64,
) -> (String, String) {
    if let Some(r) = route {
        if !r.stories.is_empty() {
            let idx = (roll as usize) % r.stories.len();
            let picked = &r.stories[idx];
            return (picked.title.clone(), picked.story.clone());
        }
    }
    (
        "旅途归来的小纪念".to_string(),
        "完成了一次愉快的桌面探险，满载着闪亮的小鱼干和好心情回来陪你啦！".to_string(),
    )
}
