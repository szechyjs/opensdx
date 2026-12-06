mod db;
mod commands;
mod connection;
mod entities;
mod formula;
mod kline;
mod kwp;
mod isotp;
mod slcan;
mod transport;

use connection::ConnectionManager;
use db::DbState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            if cfg!(debug_assertions) {
                // Debug shows CAN/ISO-TP frame-level tracing (see slcan.rs,
                // isotp.rs). Bump to `LevelFilter::Trace` temporarily to also
                // see every discarded (non-matching) CAN frame.
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Debug)
                        .build(),
                )?;
            }

            // Open the database and store it in Tauri state
            let handle = app.handle().clone();
            handle.manage(ConnectionManager::default());
            tauri::async_runtime::block_on(async move {
                let conn = db::open(app)
                    .await
                    .expect("Failed to open opensdx.sqlite");
                handle.manage(DbState(conn));
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::vehicles::get_vehicles,
            commands::ecus::get_ecus_for_vehicle,
            commands::ecus::get_ecu,
            commands::diagnostics::get_infos,
            commands::diagnostics::get_faults,
            commands::diagnostics::get_parameters,
            commands::diagnostics::get_procedures,
            commands::hardware::list_ports,
            commands::reads::read_parameter,
            commands::reads::read_info,
            commands::procedures::run_procedure,
            connection::connect_ecu,
            connection::disconnect_ecu,
            connection::connection_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
