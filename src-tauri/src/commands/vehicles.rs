use sea_orm::{EntityTrait, QueryOrder};
use serde::Serialize;
use tauri::State;

use crate::db::DbState;
use crate::entities::{prelude::*, vehicles};

#[derive(Debug, Serialize)]
pub struct VehicleSummary {
    pub id: i32,
    pub name: String,
    pub code: String,
    pub make: String,
    pub cable: String,
}

#[tauri::command]
pub async fn get_vehicles(db: State<'_, DbState>) -> Result<Vec<VehicleSummary>, String> {
    let vehicles = Vehicles::find()
        .order_by_asc(vehicles::Column::Make)
        .order_by_asc(vehicles::Column::Name)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    Ok(vehicles
        .into_iter()
        .map(|v| VehicleSummary {
            id: v.id,
            name: v.name,
            code: v.code,
            make: v.make,
            cable: v.cable,
        })
        .collect())
}
