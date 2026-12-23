//! Settings kept in the `meta` table of the telemetry database: the clock reference used to decide
//! what history expires. The monitor switch lives in `preferences.json`.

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
