//! Settings kept in the `meta` table of the telemetry database: the monitor on/off switch and the
//! clock reference used to decide what history expires.

use rusqlite::{Connection, OptionalExtension, params};

use super::storage::SystemMonitorStorage;

impl SystemMonitorStorage {
    /// The time to prune against: the saved clock reference advanced by the uptime since it was
    /// saved, never past the wall clock. See `clock.rs`.
    pub fn trusted_clock_ms(&self, wall_ms: i64) -> i64 {
        self.trusted_clock_at(
            wall_ms,
            super::clock::uptime_ms(),
            super::clock::boot_id().as_deref(),
        )
    }

    /// `trusted_clock_ms` with the uptime and boot id given, so tests can move time.
    pub(crate) fn trusted_clock_at(
        &self,
        wall_ms: i64,
        uptime_ms: Option<i64>,
        boot_id: Option<&str>,
    ) -> i64 {
        let reference = self.with_conn(read_clock_reference).ok().flatten();
        super::clock::trusted_clock_ms(reference.as_ref(), wall_ms, uptime_ms, boot_id)
    }

    /// Saves a clock reference, replacing the previous one.
    pub fn record_clock_reference(
        &self,
        reference: &super::clock::ClockReference,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('clock_reference', ?1)",
                params![reference.encode()],
            )
            .map(|_| ())
            .map_err(|err| format!("failed to save clock reference: {err}"))
        })
    }

    /// Saves `clock_ms` as the reference, read against the current uptime and boot id.
    pub(super) fn record_current_clock_reference(&self, clock_ms: i64) -> Result<(), String> {
        let (Some(uptime_ms), Some(boot_id)) = (super::clock::uptime_ms(), super::clock::boot_id())
        else {
            return Ok(());
        };
        self.record_clock_reference(&super::clock::ClockReference {
            clock_ms,
            uptime_ms,
            boot_id,
        })
    }

    /// Returns the saved monitor switch, or `None` when it has never been saved.
    pub fn monitor_enabled(&self) -> Result<Option<bool>, String> {
        self.with_conn(read_monitor_enabled)
    }

    /// Saves the monitor switch, replacing any earlier value.
    pub fn set_monitor_enabled(&self, enabled: bool) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('monitor_enabled', ?1)",
                params![bool_meta_value(enabled)],
            )
            .map(|_| ())
            .map_err(|err| format!("failed to save monitor_enabled: {err}"))
        })
    }

    /// Saves `enabled` only when no switch value exists yet, and returns the value in effect.
    pub fn adopt_monitor_enabled(&self, enabled: bool) -> Result<bool, String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO meta (key, value) VALUES ('monitor_enabled', ?1)",
                params![bool_meta_value(enabled)],
            )
            .map_err(|err| format!("failed to adopt monitor_enabled: {err}"))?;
            Ok(read_monitor_enabled(conn)?.unwrap_or(enabled))
        })
    }
}

fn bool_meta_value(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn read_clock_reference(conn: &Connection) -> Result<Option<super::clock::ClockReference>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'clock_reference'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("failed to read clock reference: {err}"))?;
    Ok(raw.and_then(|value| super::clock::ClockReference::decode(&value)))
}

fn read_monitor_enabled(conn: &Connection) -> Result<Option<bool>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'monitor_enabled'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("failed to read monitor_enabled: {err}"))?;
    Ok(match raw.as_deref() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    })
}
