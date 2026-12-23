#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::super::*;
    use crate::{
        codex_accounts::{
            CodexAccountStatus, CodexQuotaGroup, CodexQuotaSnapshot, CodexQuotaWindow,
        },
        meta_accounts::{
            MetaAccountStatus, MetaCredentialSource, MetaQuotaWindow, MetaUsageSnapshot,
        },
        openrouter_accounts::{OpenRouterCredentialSource, OpenRouterUsage},
        platon_accounts::{
            PlatonAccountStatus, PlatonCredentialSource, PlatonPoolEntry, PlatonPools,
            PlatonUsageSnapshot,
        },
    };
    use agents_manager_claude_accounts::switcher::{AccountUsage, SwitcherAccount};

    fn sample_claude(uuid: &str, name: &str, active: bool) -> SwitcherAccount {
        SwitcherAccount {
            uuid: uuid.to_owned(),
            org_uuid: "org-1".to_owned(),
            display_name: name.to_owned(),
            email: format!("{uuid}@example.com"),
            plan: "pro".to_owned(),
            active,
            usage: Some(AccountUsage {
                session: Some(33.0),
                session_reset: None,
                weekly: Some(99.0),
                weekly_reset: None,
                checked_at: "2026-12-10T12:00:00Z".to_owned(),
            }),
            problem: None,
            quota_icon: agents_manager_claude_accounts::quota_icon::QuotaIconPlan::offline(),
        }
    }

    fn sample_codex(id: &str, email: &str) -> CodexAccount {
        CodexAccount {
            id: id.to_owned(),
            email: Some(email.to_owned()),
            plan: Some("plus".to_owned()),
            status: CodexAccountStatus::Ready,
            quota: Some(CodexQuotaSnapshot {
                fetched_at: "2026-12-10T12:00:00Z".to_owned(),
                groups: vec![CodexQuotaGroup {
                    id: "default".to_owned(),
                    name: Some("Codex".to_owned()),
                    primary: Some(CodexQuotaWindow {
                        used_percent: 25,
                        window_duration_mins: Some(300),
                        resets_at: None,
                    }),
                    secondary: Some(CodexQuotaWindow {
                        used_percent: 60,
                        window_duration_mins: Some(10080),
                        resets_at: None,
                    }),
                }],
            }),
            quota_icon: Default::default(),
            stale: false,
            error: None,
        }
    }
    fn sample_platon(id: &str, alias: &str) -> PlatonAccount {
        PlatonAccount {
            id: id.to_owned(),
            name: alias.to_owned(),
            status: PlatonAccountStatus::Ready,
            credential_source: PlatonCredentialSource::SecretService,
            key_alias: Some(alias.to_owned()),
            usage: Some(PlatonUsageSnapshot {
                fetched_at: "2026-12-10T12:00:00Z".to_owned(),
                key_alias: Some(alias.to_owned()),
                blocked: Some(false),
                total_spend: None,
                credits_per_usd: None,
                currency: None,
                regime: None,
                windows: Vec::new(),
                pools: Some(PlatonPools {
                    modo: "plan".to_owned(),
                    auto: vec![PlatonPoolEntry {
                        duration: Some("7d".to_owned()),
                        max_budget: Some(100.0),
                        spent: Some(12.6),
                        pct: Some(12.6),
                        reset_at: None,
                        esgotado: Some(false),
                    }],
                    nomeados: vec![PlatonPoolEntry {
                        duration: Some("7d".to_owned()),
                        max_budget: Some(100.0),
                        spent: Some(16.0),
                        pct: Some(16.0),
                        reset_at: None,
                        esgotado: Some(false),
                    }],
                }),
                payg: None,
            }),
            quota_icon: Default::default(),
            rate_limits: None,
            stale: false,
            error: None,
        }
    }

    fn sample_meta(id: &str, name: &str, with_usage: bool) -> MetaAccount {
        MetaAccount {
            id: id.to_owned(),
            name: name.to_owned(),
            status: MetaAccountStatus::Ready,
            credential_source: MetaCredentialSource::OAuth,
            email: Some("meta@example.com".to_owned()),
            quota_icon: agents_manager_claude_accounts::quota_icon::QuotaIconPlan::offline(),
            usage: with_usage.then(|| MetaUsageSnapshot {
                fetched_at: "2026-12-10T12:00:00Z".to_owned(),
                email: Some("meta@example.com".to_owned()),
                plan: Some("pro".to_owned()),
                subscription_active: true,
                billing_kind: "subscription".to_owned(),
                five_hour: Some(MetaQuotaWindow {
                    used_percent: Some(40.0),
                    window_duration_mins: Some(300.0),
                    reset_at: None,
                }),
                weekly: Some(MetaQuotaWindow {
                    used_percent: Some(70.0),
                    window_duration_mins: Some(10080.0),
                    reset_at: None,
                }),
            }),
            stale: false,
            error: None,
        }
    }

    fn sample_openrouter(id: &str, name: &str, limit_usd: Option<f64>) -> OpenRouterAccount {
        OpenRouterAccount {
            id: id.to_owned(),
            name: name.to_owned(),
            source: OpenRouterCredentialSource::ApiKey,
            usage: Some(OpenRouterUsage {
                daily_usd: 1.0,
                weekly_usd: 3.0,
                monthly_usd: 12.0,
                limit_usd,
                remaining_usd: limit_usd.map(|l| (l - 12.0).max(0.0)),
                limit_reset: Some("monthly".to_owned()),
                expires_at: None,
            }),
            quota_icon: Default::default(),
            last_checked_at: Some("2026-12-10T12:00:00Z".to_owned()),
            error: None,
        }
    }

    #[test]
    fn resolves_pinned_provider_and_falls_back_to_active_claude() {
        let store = MultiProviderTrayStore {
            claude: Some(SwitcherStateView {
                desktop_running: false,
                active_account_id: Some("c1".to_owned()),
                accounts: vec![sample_claude("c1", "Gustavo", true)],
                ssh_import: false,
                last_switch_at: None,
                persist_failed: false,
                relaunch_failed: false,
                sync_issues: vec![],
            }),
            codex: vec![sample_codex("x1", "dev@openai.com")],
            platon: vec![sample_platon("p1", "gustavo-atplus")],
            meta: vec![sample_meta("m1", "Muse", true)],
            openrouter: vec![
                sample_openrouter("o1", "Router", Some(20.0)),
                sample_openrouter("o2", "Unlimited", None),
            ],
        };

        // Default (no pin) resolves to active Claude.
        let default_primary = store.resolve_primary(None, None).unwrap();
        assert_eq!(default_primary.key, "claude:c1");
        assert_eq!(
            default_primary.tooltip,
            "Agents Manager — Gustavo (5h: 33% · 7d: 99%)"
        );

        // Pinning Platon selects Platon with independent pool tooltip.
        let platon_primary = store.resolve_primary(Some("platon:p1"), None).unwrap();
        assert_eq!(platon_primary.key, "platon:p1");
        assert_eq!(
            platon_primary.tooltip,
            "Agents Manager — Platon · gustavo-atplus (Auto 7d: 13% · Named 7d: 16%)"
        );

        // Pinning Codex formats 5h + 7d durations.
        let codex_primary = store.resolve_primary(Some("codex:x1"), None).unwrap();
        assert_eq!(
            codex_primary.tooltip,
            "Agents Manager — Codex · dev@openai.com (5h: 25% · 7d: 60%)"
        );

        // Pinning Meta formats 5h + 7d.
        let meta_primary = store.resolve_primary(Some("meta:m1"), None).unwrap();
        assert_eq!(
            meta_primary.tooltip,
            "Agents Manager — Meta · Muse (5h: 40% · 7d: 70%)"
        );

        // Pinning OpenRouter with limit calculates 60% used.
        let or_primary = store.resolve_primary(Some("openrouter:o1"), None).unwrap();
        assert_eq!(
            or_primary.tooltip,
            "Agents Manager — OpenRouter · Router (Limit (monthly): 60%)"
        );

        // OpenRouter without limit renders Offline.
        let or_unlimited = store.resolve_primary(Some("openrouter:o2"), None).unwrap();
        assert_eq!(or_unlimited.snapshot, TrayUsageSnapshot::Offline);

        // Missing pinned account falls back to active Claude.
        let fallback = store.resolve_primary(Some("platon:removed"), None).unwrap();
        assert_eq!(fallback.key, "claude:c1");
    }

    #[test]
    fn accounts_with_problems_render_offline_in_tray() {
        let mut meta = sample_meta("m1", "Muse", true);
        meta.status = MetaAccountStatus::LoginRequired;
        let meta_entries = meta_entries_from_accounts(&[meta], None);
        assert_eq!(meta_entries[0].snapshot, TrayUsageSnapshot::Offline);

        let mut stale_meta = sample_meta("m2", "Muse", true);
        stale_meta.stale = true;
        let stale_entries = meta_entries_from_accounts(&[stale_meta], None);
        assert_eq!(stale_entries[0].snapshot, TrayUsageSnapshot::Offline);

        let mut openrouter = sample_openrouter("o1", "Router", Some(20.0));
        openrouter.error = Some("OpenRouter rejected this key.".to_owned());
        let or_entries = openrouter_entries_from_accounts(&[openrouter]);
        assert_eq!(or_entries[0].snapshot, TrayUsageSnapshot::Offline);

        let mut platon = sample_platon("p1", "gustavo-atplus");
        platon.usage.as_mut().expect("usage").blocked = Some(true);
        let platon_entries = platon_entries_from_accounts(&[platon]);
        assert_eq!(platon_entries[0].snapshot, TrayUsageSnapshot::Offline);
    }

    #[test]
    fn weekly_bottleneck_preference_gates_snapshots_and_normalizes() {
        // Absent config = legacy defaults (all 5h+7d providers enabled).
        assert!(weekly_bottleneck_enabled(None, "claude"));
        assert!(weekly_bottleneck_enabled(None, "codex"));
        assert!(weekly_bottleneck_enabled(None, "meta"));
        assert!(!weekly_bottleneck_enabled(None, "platon"));

        // Explicit empty list disables every provider.
        let disabled = PersistedTrayIconsConfig {
            weekly_bottleneck_providers: Some(Vec::new()),
            ..PersistedTrayIconsConfig::default()
        };
        assert!(!weekly_bottleneck_enabled(Some(&disabled), "claude"));

        // Normalization keeps known 5h+7d providers only, deduplicated.
        let normalized = normalize_weekly_bottleneck_providers(vec![
            "codex".to_owned(),
            "platon".to_owned(),
            " codex ".to_owned(),
            "meta".to_owned(),
        ]);
        assert_eq!(normalized, vec!["codex".to_owned(), "meta".to_owned()]);
    }

    #[test]
    fn resolves_extras_from_favorites_excluding_effective_primary() {
        let store = MultiProviderTrayStore {
            claude: Some(SwitcherStateView {
                desktop_running: false,
                active_account_id: Some("c1".to_owned()),
                accounts: vec![
                    sample_claude("c1", "Gustavo", true),
                    sample_claude("c2", "Work", false),
                ],
                ssh_import: false,
                last_switch_at: None,
                persist_failed: false,
                relaunch_failed: false,
                sync_issues: vec![],
            }),
            codex: vec![sample_codex("x1", "dev@openai.com")],
            platon: vec![sample_platon("p1", "gustavo-atplus")],
            meta: Vec::new(),
            openrouter: Vec::new(),
        };

        let favorites = vec![
            "claude:c1".to_owned(),
            "platon:p1".to_owned(),
            "codex:x1".to_owned(),
        ];
        let extras = store.resolve_extras(Some("platon:p1"), &favorites, None);
        let keys: Vec<&str> = extras.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, vec!["claude:c1", "codex:x1"]);

        // Empty favorites falls back to other Claude accounts.
        let legacy_extras = store.resolve_extras(Some("claude:c1"), &[], None);
        let legacy_keys: Vec<&str> = legacy_extras.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(legacy_keys, vec!["claude:c2"]);
    }

    #[test]
    fn persisted_tray_icons_config_round_trips() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tray-icons.json");
        assert_eq!(
            load_tray_icons_config_from(&path),
            PersistedTrayIconsConfig::default()
        );

        let config = PersistedTrayIconsConfig {
            gauge_palettes: Default::default(),
            primary_account_key: Some("platon:p1".to_owned()),
            favorite_account_keys: vec!["claude:c1".to_owned(), "platon:p1".to_owned()],
            extras_expanded: true,
            monitor_icons_expanded: true,
            monitor_metric_keys: vec!["cpu".to_owned(), "ram".to_owned()],
            weekly_bottleneck_providers: None,
            gauge_thresholds: None,
        };
        save_tray_icons_config_to(&path, &config).unwrap();
        assert_eq!(load_tray_icons_config_from(&path), config);
    }
}
