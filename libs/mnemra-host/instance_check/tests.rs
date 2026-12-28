//! Spec-derived tests for the instance check (V0 R-0117, R-0118, R-0119-g,
//! R-0120-c (7)). Every value here is seeded; none is a production version.
//!
//! A refusal case starts from facts that meet every clause, changes one thing,
//! and compares the whole result list, so it cannot pass on a neighbouring
//! reason.

use std::time::Duration;

use super::*;

const OWNER: &str = "owner_role";
const SERVING_ROLE: &str = "serving_role";
const MIGRATIONS: &[u32] = &[1, 2, 3];
const MANIFEST: &[(&str, &str)] = &[("mnemra", "alpha"), ("mnemra", "beta")];

const fn v(major: u32, minor: u32, patch: u32) -> PgvectorVersion {
    PgvectorVersion {
        major,
        minor,
        patch,
    }
}

const fn mf(major: u32, floor: u32) -> MajorFloor {
    MajorFloor { major, floor }
}

/// One key, floor `160010`; pgvector floor `0.8.7`.
const ONE_KEY: SupportTable = SupportTable {
    majors: &[mf(16, 160_010)],
    pgvector_floor: v(0, 8, 7),
};

/// Two keys, written out of order on purpose.
const TWO_KEYS: SupportTable = SupportTable {
    majors: &[mf(17, 170_004), mf(16, 160_010)],
    pgvector_floor: v(0, 8, 7),
};

fn requirements(table: &'static SupportTable) -> Requirements<'static> {
    Requirements {
        support: table,
        serving_role: SERVING_ROLE,
        owner_role: OWNER,
        migrations: MIGRATIONS,
        rls_manifest: &[],
    }
}

fn tcp(ssl: Read<bool>) -> Transport {
    Transport::Tcp {
        ssl,
        verify_full: true,
    }
}

fn session() -> Session {
    Session {
        transport: tcp(Ok(true)),
        session_user: Ok(SERVING_ROLE.to_owned()),
        current_user: Ok(SERVING_ROLE.to_owned()),
        server_version_num: Ok(160_010),
        pgvector_version: Ok(Some("0.8.7".to_owned())),
        role_attributes: Ok(RoleAttributes::default()),
        owned_relations: Ok(Vec::new()),
        memberships: Ok(Vec::new()),
        schema_owner: Ok(Some(OWNER.to_owned())),
        create_schemas: Ok(Vec::new()),
        database_create: Ok(false),
        fsync: Ok("on".to_owned()),
        full_page_writes: Ok("on".to_owned()),
        synchronous_commit: Ok("on".to_owned()),
        data_sync_retry: Ok("off".to_owned()),
        rls_tables: Ok(Vec::new()),
        tenant_tables: Ok(Vec::new()),
        server_encoding: Ok("UTF8".to_owned()),
        password_encryption: Ok("scram-sha-256".to_owned()),
        log_parameter_max_length: Ok("0".to_owned()),
        log_parameter_max_length_on_error: Ok("0".to_owned()),
        applied_migrations: Ok(Some(MIGRATIONS.to_vec())),
    }
}

fn denied<T>() -> Read<T> {
    Err(ReadError::Failed("permission_denied"))
}

fn timed_out<T>() -> Read<T> {
    Err(ReadError::Deadline)
}

fn unverifiable(setting: &'static str) -> ClauseStatus {
    ClauseStatus::Unverifiable {
        setting,
        error: "permission_denied".to_owned(),
    }
}

fn unmet(reason: UnmetReason) -> ClauseStatus {
    ClauseStatus::Unmet(reason)
}

fn not_applicable() -> ClauseStatus {
    ClauseStatus::NotApplicable {
        why: "manifest_tables: 0",
    }
}

fn check_with(req: &Requirements<'_>, change: impl FnOnce(&mut Session)) -> Vec<ClauseResult> {
    let mut facts = session();
    change(&mut facts);
    decide(
        &InstanceFacts {
            connection: Ok(facts),
        },
        req,
    )
}

fn check(change: impl FnOnce(&mut Session)) -> Vec<ClauseResult> {
    check_with(&requirements(&ONE_KEY), change)
}

/// Every clause `met` except `target`; R-0117-e is `not_applicable` while the
/// manifest is empty and `met` otherwise.
#[track_caller]
fn assert_only(
    results: &[ClauseResult],
    req: &Requirements<'_>,
    target: Clause,
    status: ClauseStatus,
) {
    let expected: Vec<ClauseResult> = Clause::R0117
        .into_iter()
        .map(|clause| ClauseResult {
            clause,
            status: if clause == target {
                status.clone()
            } else if clause == Clause::E && req.rls_manifest.is_empty() {
                not_applicable()
            } else {
                ClauseStatus::Met
            },
        })
        .collect();
    assert_eq!(results, expected.as_slice());
}

#[track_caller]
fn assert_clause(change: impl FnOnce(&mut Session), target: Clause, status: ClauseStatus) {
    let req = requirements(&ONE_KEY);
    assert_only(&check_with(&req, change), &req, target, status);
}

#[test]
fn facts_that_meet_every_clause_report_no_refusal() {
    assert_clause(|_| {}, Clause::A, ClauseStatus::Met);
}

#[test]
fn clause_ids_are_the_spec_ids_in_table_order() {
    let ids: Vec<&str> = Clause::R0117.into_iter().map(Clause::id).collect();
    assert_eq!(
        ids,
        [
            "R-0117-a", "R-0117-b", "R-0117-c", "R-0117-d", "R-0117-e", "R-0117-f", "R-0117-g",
            "R-0117-h", "R-0117-i", "R-0117-k", "R-0117-l"
        ]
    );
}

// --- R-0117-a --------------------------------------------------------------

fn too_old(found: u32, supported: &[MajorFloor], minor_floor: Option<u32>) -> ClauseStatus {
    unmet(UnmetReason::PgVersionUnsupported {
        found,
        supported: supported.to_vec(),
        minor_floor,
    })
}

#[test]
fn r0117a_a_server_at_its_keys_floor_is_met() {
    assert_clause(
        |s| s.server_version_num = Ok(160_010),
        Clause::A,
        ClauseStatus::Met,
    );
}

#[test]
fn r0117a_a_server_one_below_its_floor_is_unmet_with_that_floor() {
    assert_clause(
        |s| s.server_version_num = Ok(160_009),
        Clause::A,
        too_old(160_009, &[mf(16, 160_010)], Some(160_010)),
    );
}

#[test]
fn r0117a_a_major_that_is_not_a_key_lists_every_key_ascending_with_no_floor() {
    let req = requirements(&TWO_KEYS);
    let results = check_with(&req, |s| s.server_version_num = Ok(150_004));
    assert_only(
        &results,
        &req,
        Clause::A,
        too_old(150_004, &[mf(16, 160_010), mf(17, 170_004)], None),
    );
}

#[test]
fn r0117a_each_key_is_judged_against_its_own_floor() {
    let req = requirements(&TWO_KEYS);
    let results = check_with(&req, |s| s.server_version_num = Ok(170_003));
    assert_only(
        &results,
        &req,
        Clause::A,
        too_old(170_003, &[mf(16, 160_010), mf(17, 170_004)], Some(170_004)),
    );
}

#[test]
fn r0117a_raising_a_floor_in_the_table_alone_flips_a_fixed_record() {
    const RAISED: SupportTable = SupportTable {
        majors: &[mf(16, 160_011)],
        pgvector_floor: v(0, 8, 7),
    };
    let req = requirements(&RAISED);
    let results = check_with(&req, |_| {});
    assert_only(
        &results,
        &req,
        Clause::A,
        too_old(160_010, &[mf(16, 160_011)], Some(160_011)),
    );
}

#[test]
fn r0117a_a_denied_version_read_is_unverifiable() {
    assert_clause(
        |s| s.server_version_num = denied(),
        Clause::A,
        unverifiable("server_version_num"),
    );
}

// --- R-0117-b --------------------------------------------------------------

fn pgvector(found: &'static str) -> impl FnOnce(&mut Session) {
    move |s| s.pgvector_version = Ok(Some(found.to_owned()))
}

#[test]
fn r0117b_a_version_at_the_floor_is_met() {
    assert_clause(pgvector("0.8.7"), Clause::B, ClauseStatus::Met);
}

#[test]
fn r0117b_a_version_below_the_floor_is_unsupported() {
    assert_clause(
        pgvector("0.8.6"),
        Clause::B,
        unmet(UnmetReason::PgvectorVersionUnsupported {
            found: v(0, 8, 6),
            floor: v(0, 8, 7),
        }),
    );
}

#[test]
fn r0117b_versions_compare_numerically_not_as_strings() {
    assert!(
        "0.8.10".cmp("0.8.7").is_lt(),
        "the seed must sort below as a string"
    );
    assert_clause(pgvector("0.8.10"), Clause::B, ClauseStatus::Met);
}

#[test]
fn r0117b_raising_the_floor_alone_flips_a_fixed_record() {
    const RAISED: SupportTable = SupportTable {
        majors: &[mf(16, 160_010)],
        pgvector_floor: v(0, 8, 8),
    };
    let req = requirements(&RAISED);
    let results = check_with(&req, |_| {});
    assert_only(
        &results,
        &req,
        Clause::B,
        unmet(UnmetReason::PgvectorVersionUnsupported {
            found: v(0, 8, 7),
            floor: v(0, 8, 8),
        }),
    );
}

#[test]
fn r0117b_a_version_that_is_not_three_integers_is_unverifiable() {
    for found in [
        "0.8.7-dev",
        "latest",
        "",
        "0.8",
        "0.8.7.1",
        "0.+8.7",
        "0..7",
        " 0.8.7",
        "0.8.99999999999",
    ] {
        let results = check(pgvector(found));
        let b = results.iter().find(|r| r.clause == Clause::B);
        assert!(
            matches!(
                b.map(|r| &r.status),
                Some(ClauseStatus::Unverifiable {
                    setting: "pgvector_version",
                    error,
                }) if error.contains(found)
            ),
            "{found:?} gave {b:?}"
        );
    }
}

#[test]
fn r0117b_a_missing_extension_names_the_operators_step() {
    assert_clause(
        |s| s.pgvector_version = Ok(None),
        Clause::B,
        unmet(UnmetReason::PgvectorMissing),
    );
    let guidance = UnmetReason::PgvectorMissing.guidance();
    assert!(
        guidance.is_some_and(|g| g.contains("CREATE EXTENSION vector")),
        "{guidance:?}"
    );
}

#[test]
fn r0117b_a_denied_extension_read_is_unverifiable() {
    assert_clause(
        |s| s.pgvector_version = denied(),
        Clause::B,
        unverifiable("pgvector_version"),
    );
}

// --- R-0117-c --------------------------------------------------------------

type Grant = fn(&mut RoleAttributes);
type Change = fn(&mut Session);

#[test]
fn each_role_attribute_is_refused_by_name() {
    let cases: [(&str, Grant); 5] = [
        ("superuser", |a| a.superuser = true),
        ("bypassrls", |a| a.bypassrls = true),
        ("createrole", |a| a.createrole = true),
        ("createdb", |a| a.createdb = true),
        ("replication", |a| a.replication = true),
    ];
    for (attribute, set) in cases {
        let mut attributes = RoleAttributes::default();
        set(&mut attributes);
        assert_clause(
            |s| s.role_attributes = Ok(attributes),
            Clause::C,
            unmet(UnmetReason::RoleOverprivileged { attribute }),
        );
    }
}

#[test]
fn an_owned_relation_is_refused() {
    assert_clause(
        |s| s.owned_relations = Ok(vec!["alpha".to_owned()]),
        Clause::C,
        unmet(UnmetReason::RoleOwnsRelation {
            table: "alpha".to_owned(),
        }),
    );
}

#[test]
fn membership_of_any_other_role_is_refused_naming_it() {
    for role in [
        OWNER,
        "pg_execute_server_program",
        "pg_read_server_files",
        "pg_write_server_files",
        "pg_read_all_data",
        "pg_write_all_data",
        "pg_signal_backend",
        "some_operator_role",
    ] {
        assert_clause(
            |s| s.memberships = Ok(vec![role.to_owned()]),
            Clause::C,
            unmet(UnmetReason::RoleMembership {
                role: role.to_owned(),
            }),
        );
    }
}

#[test]
fn create_on_a_schema_is_refused() {
    assert_clause(
        |s| s.create_schemas = Ok(vec!["public".to_owned()]),
        Clause::C,
        unmet(UnmetReason::RoleSchemaCreate {
            schema: "public".to_owned(),
        }),
    );
}

#[test]
fn create_on_the_database_is_refused() {
    assert_clause(
        |s| s.database_create = Ok(true),
        Clause::C,
        unmet(UnmetReason::RoleDatabaseCreate),
    );
}

/// A role that owns the mnemra schema also holds `CREATE` on it. The spec's
/// observable for that seed is `schema_owner_mismatch`.
#[test]
fn a_schema_owned_by_the_serving_role_is_an_owner_mismatch() {
    assert_clause(
        |s| {
            s.schema_owner = Ok(Some("serving_role".to_owned()));
            s.create_schemas = Ok(vec!["mnemra".to_owned()]);
        },
        Clause::C,
        unmet(UnmetReason::SchemaOwnerMismatch {
            schema: "mnemra".to_owned(),
            owner: "serving_role".to_owned(),
        }),
    );
}

#[test]
fn an_absent_schema_is_not_met() {
    assert_clause(
        |s| s.schema_owner = Ok(None),
        Clause::C,
        ClauseStatus::Unverifiable {
            setting: "schema_owner",
            error: "schema_absent".to_owned(),
        },
    );
}

#[test]
fn each_denied_role_read_is_unverifiable() {
    let cases: [(&str, Change); 8] = [
        ("session_user", |s| s.session_user = denied()),
        ("current_user", |s| s.current_user = denied()),
        ("role_attributes", |s| s.role_attributes = denied()),
        ("owned_relations", |s| s.owned_relations = denied()),
        ("role_memberships", |s| s.memberships = denied()),
        ("schema_owner", |s| s.schema_owner = denied()),
        ("schema_create", |s| s.create_schemas = denied()),
        ("database_create", |s| s.database_create = denied()),
    ];
    for (setting, deny) in cases {
        assert_clause(deny, Clause::C, unverifiable(setting));
    }
}

/// Each side of the comparison differs in turn from the configured role.
const SPLIT_SESSIONS: [(&str, &str); 2] =
    [("login_role", SERVING_ROLE), (SERVING_ROLE, "set_role")];

#[test]
fn a_session_running_as_another_role_than_it_logged_in_as_is_refused() {
    for (session_user, current_user) in SPLIT_SESSIONS {
        assert_clause(
            |s| {
                s.session_user = Ok(session_user.to_owned());
                s.current_user = Ok(current_user.to_owned());
            },
            Clause::C,
            unmet(UnmetReason::RoleSessionMismatch {
                session_user: session_user.to_owned(),
                current_user: current_user.to_owned(),
            }),
        );
    }
}

/// `SET ROLE NONE` restores the login role, so the mismatch is reported before
/// anything the current role's attributes say.
#[test]
fn a_session_mismatch_is_reported_before_the_role_attributes() {
    for (session_user, current_user) in SPLIT_SESSIONS {
        assert_clause(
            |s| {
                s.session_user = Ok(session_user.to_owned());
                s.current_user = Ok(current_user.to_owned());
                s.role_attributes = denied();
            },
            Clause::C,
            unmet(UnmetReason::RoleSessionMismatch {
                session_user: session_user.to_owned(),
                current_user: current_user.to_owned(),
            }),
        );
    }
}

/// A login role can have `session_authorization` preset, so that both names
/// read as one other role.
#[test]
fn a_session_agreeing_on_a_role_the_url_does_not_name_is_refused() {
    assert_clause(
        |s| {
            s.session_user = Ok("other_role".to_owned());
            s.current_user = Ok("other_role".to_owned());
            s.role_attributes = denied();
        },
        Clause::C,
        unmet(UnmetReason::RoleSessionMismatch {
            session_user: "other_role".to_owned(),
            current_user: "other_role".to_owned(),
        }),
    );
}

#[test]
fn a_session_whose_three_role_names_agree_is_met() {
    let req = Requirements {
        serving_role: "configured_role",
        ..requirements(&ONE_KEY)
    };
    let results = check_with(&req, |s| {
        s.session_user = Ok("configured_role".to_owned());
        s.current_user = Ok("configured_role".to_owned());
    });
    assert_only(&results, &req, Clause::C, ClauseStatus::Met);
}

#[test]
fn an_empty_role_name_is_not_a_role_name() {
    let cases: [(&str, Change); 2] = [
        ("session_user", |s| {
            s.session_user = Ok(String::new());
            s.current_user = Ok(String::new());
        }),
        ("current_user", |s| s.current_user = Ok(String::new())),
    ];
    for (setting, blank) in cases {
        assert_clause(
            blank,
            Clause::C,
            ClauseStatus::Unverifiable {
                setting,
                error: "empty".to_owned(),
            },
        );
    }
}

#[test]
fn a_schema_owned_by_the_connected_role_is_refused_even_when_configured_as_owner() {
    let req = Requirements {
        owner_role: SERVING_ROLE,
        ..requirements(&ONE_KEY)
    };
    let results = check_with(&req, |s| s.schema_owner = Ok(Some(SERVING_ROLE.to_owned())));
    assert_only(
        &results,
        &req,
        Clause::C,
        unmet(UnmetReason::SchemaOwnerMismatch {
            schema: "mnemra".to_owned(),
            owner: SERVING_ROLE.to_owned(),
        }),
    );
}

// --- R-0117-d, -g, -k, -l --------------------------------------------------

type Set = fn(&mut Session, Read<String>);

#[test]
fn each_weakened_durability_setting_is_refused() {
    let cases: [(&str, &str, Set); 5] = [
        ("fsync", "off", |s, x| s.fsync = x),
        ("full_page_writes", "off", |s, x| s.full_page_writes = x),
        ("synchronous_commit", "off", |s, x| s.synchronous_commit = x),
        ("synchronous_commit", "", |s, x| s.synchronous_commit = x),
        ("data_sync_retry", "on", |s, x| s.data_sync_retry = x),
    ];
    for (setting, value, set) in cases {
        assert_clause(
            |s| set(s, Ok(value.to_owned())),
            Clause::D,
            unmet(UnmetReason::DurabilityOff {
                setting,
                value: value.to_owned(),
            }),
        );
    }
}

#[test]
fn every_flushing_synchronous_commit_value_is_met() {
    for value in ["local", "on", "remote_write", "remote_apply"] {
        assert_clause(
            |s| s.synchronous_commit = Ok(value.to_owned()),
            Clause::D,
            ClauseStatus::Met,
        );
    }
}

#[test]
fn each_denied_setting_read_is_unverifiable_under_its_clause() {
    let cases: [(Clause, &str, Set); 8] = [
        (Clause::D, "fsync", |s, x| s.fsync = x),
        (Clause::D, "full_page_writes", |s, x| s.full_page_writes = x),
        (Clause::D, "synchronous_commit", |s, x| {
            s.synchronous_commit = x
        }),
        (Clause::D, "data_sync_retry", |s, x| s.data_sync_retry = x),
        (Clause::G, "server_encoding", |s, x| s.server_encoding = x),
        (Clause::K, "password_encryption", |s, x| {
            s.password_encryption = x;
        }),
        (Clause::L, "log_parameter_max_length", |s, x| {
            s.log_parameter_max_length = x;
        }),
        (Clause::L, "log_parameter_max_length_on_error", |s, x| {
            s.log_parameter_max_length_on_error = x;
        }),
    ];
    for (clause, setting, set) in cases {
        assert_clause(|s| set(s, denied()), clause, unverifiable(setting));
    }
}

#[test]
fn a_non_utf8_database_is_refused() {
    assert_clause(
        |s| s.server_encoding = Ok("LATIN1".to_owned()),
        Clause::G,
        unmet(UnmetReason::EncodingUnsupported {
            found: "LATIN1".to_owned(),
        }),
    );
}

#[test]
fn md5_password_hashing_is_refused() {
    assert_clause(
        |s| s.password_encryption = Ok("md5".to_owned()),
        Clause::K,
        unmet(UnmetReason::PasswordEncryptionWeak {
            found: "md5".to_owned(),
        }),
    );
}

#[test]
fn either_parameter_logging_setting_is_refused() {
    let cases: [(&str, Set); 2] = [
        ("log_parameter_max_length", |s, x| {
            s.log_parameter_max_length = x;
        }),
        ("log_parameter_max_length_on_error", |s, x| {
            s.log_parameter_max_length_on_error = x;
        }),
    ];
    for (setting, set) in cases {
        assert_clause(
            |s| set(s, Ok("-1".to_owned())),
            Clause::L,
            unmet(UnmetReason::ParameterLoggingOn {
                setting,
                value: "-1".to_owned(),
            }),
        );
    }
}

// --- R-0117-e --------------------------------------------------------------

fn forced(name: &str) -> RlsTable {
    RlsTable {
        schema: "mnemra".to_owned(),
        name: name.to_owned(),
        enabled: true,
        forced: true,
    }
}

fn pair(name: &str) -> (String, String) {
    ("mnemra".to_owned(), name.to_owned())
}

#[track_caller]
fn assert_rls(change: impl FnOnce(&mut Session), status: ClauseStatus) {
    let req = Requirements {
        rls_manifest: MANIFEST,
        ..requirements(&ONE_KEY)
    };
    let results = check_with(&req, |s| {
        s.rls_tables = Ok(vec![forced("alpha"), forced("beta")]);
        s.tenant_tables = Ok(vec![pair("alpha"), pair("beta")]);
        change(s);
    });
    assert_only(&results, &req, Clause::E, status);
}

#[test]
fn the_shipped_rls_manifest_is_empty_and_reports_not_applicable_never_met() {
    assert_eq!(RLS_MANIFEST, &[] as &[(&str, &str)]);
    let req = Requirements {
        rls_manifest: RLS_MANIFEST,
        ..requirements(&ONE_KEY)
    };
    assert_only(&check_with(&req, |_| {}), &req, Clause::E, not_applicable());
}

#[test]
fn not_applicable_never_co_occurs_with_a_non_empty_manifest() {
    let req = Requirements {
        rls_manifest: MANIFEST,
        ..requirements(&ONE_KEY)
    };
    let tables: [Read<Vec<RlsTable>>; 3] = [
        Ok(vec![forced("alpha"), forced("beta")]),
        Ok(Vec::new()),
        denied(),
    ];
    let tenants: [Read<Vec<(String, String)>>; 3] =
        [Ok(vec![pair("alpha")]), Ok(Vec::new()), denied()];
    for found in &tables {
        for tenant in &tenants {
            let results = check_with(&req, |s| {
                s.rls_tables = found.clone();
                s.tenant_tables = tenant.clone();
            });
            let e = results.iter().find(|r| r.clause == Clause::E);
            assert!(
                e.is_some_and(|r| !matches!(r.status, ClauseStatus::NotApplicable { .. })),
                "{e:?}"
            );
        }
    }
}

#[test]
fn every_manifest_table_forced_is_met() {
    assert_rls(|_| {}, ClauseStatus::Met);
}

#[test]
fn a_table_without_enabled_or_forced_rls_is_refused() {
    for (enabled, force) in [(false, true), (true, false), (false, false)] {
        assert_rls(
            |s| {
                let weak = RlsTable {
                    enabled,
                    forced: force,
                    ..forced("beta")
                };
                s.rls_tables = Ok(vec![forced("alpha"), weak]);
            },
            unmet(UnmetReason::RlsNotForced {
                table: "mnemra.beta".to_owned(),
            }),
        );
    }
}

#[test]
fn a_manifest_table_the_catalog_lacks_is_missing() {
    assert_rls(
        |s| s.rls_tables = Ok(vec![forced("alpha")]),
        unmet(UnmetReason::RlsManifestMismatch {
            missing: vec!["mnemra.beta".to_owned()],
            extra: Vec::new(),
        }),
    );
}

#[test]
fn a_tenant_table_outside_the_manifest_is_extra() {
    assert_rls(
        |s| s.tenant_tables = Ok(vec![pair("alpha"), pair("gamma")]),
        unmet(UnmetReason::RlsManifestMismatch {
            missing: Vec::new(),
            extra: vec!["mnemra.gamma".to_owned()],
        }),
    );
}

#[test]
fn a_denied_catalog_read_is_unverifiable_with_a_manifest() {
    assert_rls(|s| s.rls_tables = denied(), unverifiable("rls_tables"));
    assert_rls(
        |s| s.tenant_tables = denied(),
        unverifiable("tenant_tables"),
    );
}

#[test]
fn a_manifest_table_absent_from_the_tenant_read_is_unverifiable() {
    for tenants in [vec![pair("alpha")], Vec::new()] {
        assert_rls(
            |s| s.tenant_tables = Ok(tenants),
            ClauseStatus::Unverifiable {
                setting: "tenant_tables",
                error: "manifest_table_absent".to_owned(),
            },
        );
    }
}

/// A dropped table leaves both reads; it is still reported as missing.
#[test]
fn a_dropped_manifest_table_is_missing_not_unverifiable() {
    assert_rls(
        |s| {
            s.rls_tables = Ok(vec![forced("alpha")]);
            s.tenant_tables = Ok(vec![pair("alpha")]);
        },
        unmet(UnmetReason::RlsManifestMismatch {
            missing: vec!["mnemra.beta".to_owned()],
            extra: Vec::new(),
        }),
    );
}

#[test]
fn every_row_for_a_manifest_table_must_be_forced() {
    let weak = || RlsTable {
        forced: false,
        ..forced("beta")
    };
    for rows in [
        vec![forced("alpha"), forced("beta"), weak()],
        vec![forced("alpha"), weak(), forced("beta")],
    ] {
        assert_rls(
            |s| s.rls_tables = Ok(rows),
            unmet(UnmetReason::RlsNotForced {
                table: "mnemra.beta".to_owned(),
            }),
        );
    }
}

// --- R-0117-f, -h, -i ------------------------------------------------------

#[test]
fn a_tcp_backend_without_tls_is_refused() {
    assert_clause(
        |s| s.transport = tcp(Ok(false)),
        Clause::F,
        unmet(UnmetReason::TransportUnencrypted),
    );
}

/// TLS on the wire does not authenticate the server without `verify-full`.
#[test]
fn a_tcp_connection_without_verify_full_is_unauthenticated() {
    for ssl in [Ok(true), Ok(false), denied()] {
        assert_clause(
            |s| {
                s.transport = Transport::Tcp {
                    ssl,
                    verify_full: false,
                };
            },
            Clause::F,
            unmet(UnmetReason::TransportUnauthenticated {
                reason: "sslmode_below_floor",
            }),
        );
    }
    let reason = UnmetReason::TransportUnauthenticated {
        reason: "sslmode_below_floor",
    };
    assert_eq!(
        reason.guidance(),
        None,
        "the socket guidance does not apply"
    );
}

#[test]
fn a_denied_tls_read_is_unverifiable() {
    assert_clause(
        |s| s.transport = tcp(denied()),
        Clause::F,
        unverifiable("ssl"),
    );
}

#[test]
fn a_peer_checked_socket_is_met() {
    assert_clause(
        |s| s.transport = Transport::Socket,
        Clause::F,
        ClauseStatus::Met,
    );
}

#[test]
fn no_migrations_table_is_schema_missing() {
    assert_clause(
        |s| s.applied_migrations = Ok(None),
        Clause::H,
        unmet(UnmetReason::SchemaMissing),
    );
}

#[test]
fn unapplied_migrations_are_counted() {
    assert_clause(
        |s| s.applied_migrations = Ok(Some(vec![1])),
        Clause::H,
        unmet(UnmetReason::SchemaPendingMigrations { count: 2 }),
    );
}

#[test]
fn a_migration_the_binary_does_not_carry_is_newer_even_with_others_pending() {
    for applied in [vec![1, 2, 3, 9], vec![1, 9]] {
        assert_clause(
            |s| s.applied_migrations = Ok(Some(applied)),
            Clause::H,
            unmet(UnmetReason::SchemaNewerThanBinary {
                found: 9,
                expected: 3,
            }),
        );
    }
}

#[test]
fn a_binary_carrying_no_migrations_is_refused() {
    let req = Requirements {
        migrations: &[],
        ..requirements(&ONE_KEY)
    };
    for applied in [Vec::new(), MIGRATIONS.to_vec()] {
        let results = check_with(&req, |s| s.applied_migrations = Ok(Some(applied)));
        assert_only(
            &results,
            &req,
            Clause::H,
            ClauseStatus::Unverifiable {
                setting: "migrations",
                error: "binary_carries_none".to_owned(),
            },
        );
    }
}

#[test]
fn a_denied_migrations_read_is_unverifiable() {
    assert_clause(
        |s| s.applied_migrations = denied(),
        Clause::H,
        unverifiable("migrations"),
    );
}

/// Every read timed out: no clause that needs one is decided. R-0117-i holds (a
/// session exists) and R-0117-e reads nothing under an empty manifest.
#[test]
fn a_deadline_leaves_every_undecided_clause_unverifiable_on_the_check() {
    let results = check(|s| {
        s.transport = tcp(timed_out());
        s.session_user = timed_out();
        s.current_user = timed_out();
        s.server_version_num = timed_out();
        s.pgvector_version = timed_out();
        s.role_attributes = timed_out();
        s.owned_relations = timed_out();
        s.memberships = timed_out();
        s.schema_owner = timed_out();
        s.create_schemas = timed_out();
        s.database_create = timed_out();
        s.fsync = timed_out();
        s.full_page_writes = timed_out();
        s.synchronous_commit = timed_out();
        s.data_sync_retry = timed_out();
        s.rls_tables = timed_out();
        s.tenant_tables = timed_out();
        s.server_encoding = timed_out();
        s.password_encryption = timed_out();
        s.log_parameter_max_length = timed_out();
        s.log_parameter_max_length_on_error = timed_out();
        s.applied_migrations = timed_out();
    });
    let expected: Vec<ClauseResult> = Clause::R0117
        .into_iter()
        .map(|clause| ClauseResult {
            clause,
            status: match clause {
                Clause::I => ClauseStatus::Met,
                Clause::E => not_applicable(),
                _ => ClauseStatus::Unverifiable {
                    setting: "check",
                    error: "deadline".to_owned(),
                },
            },
        })
        .collect();
    assert_eq!(results, expected);
}

/// With no session, the clause that names the cause is unmet and every other
/// clause is `unverifiable`: nothing else was read.
#[track_caller]
fn assert_no_session(failure: ConnectFailure, cause: Clause, reason: UnmetReason) {
    let results = decide(
        &InstanceFacts {
            connection: Err(failure),
        },
        &requirements(&ONE_KEY),
    );
    let clauses: Vec<Clause> = results.iter().map(|r| r.clause).collect();
    assert_eq!(clauses, Clause::R0117);
    for result in results {
        if result.clause == cause {
            assert_eq!(result.status, unmet(reason.clone()));
        } else {
            assert!(
                matches!(
                    result.status,
                    ClauseStatus::Unverifiable {
                        setting: "connection",
                        ..
                    }
                ),
                "{result:?}"
            );
        }
    }
}

#[test]
fn each_connect_failure_is_reported_under_reachability() {
    let detail = "class";
    assert_no_session(
        ConnectFailure::Unreachable { detail },
        Clause::I,
        UnmetReason::Unreachable { detail },
    );
    assert_no_session(
        ConnectFailure::AuthFailed { detail },
        Clause::I,
        UnmetReason::AuthFailed { detail },
    );
    assert_no_session(
        ConnectFailure::ConnectDenied { detail },
        Clause::I,
        UnmetReason::ConnectDenied { detail },
    );
}

#[test]
fn a_refused_socket_peer_is_reported_under_transport() {
    let reason = "socket_directory_writable";
    assert_no_session(
        ConnectFailure::PeerRefused { reason },
        Clause::F,
        UnmetReason::TransportUnauthenticated { reason },
    );
}

#[test]
fn reason_codes_are_the_spec_names() {
    let s = String::new;
    let cases = [
        (
            UnmetReason::RoleSessionMismatch {
                session_user: s(),
                current_user: s(),
            },
            "role_session_mismatch",
        ),
        (
            UnmetReason::PgVersionUnsupported {
                found: 0,
                supported: Vec::new(),
                minor_floor: None,
            },
            "pg_version_unsupported",
        ),
        (UnmetReason::PgvectorMissing, "pgvector_missing"),
        (
            UnmetReason::PgvectorVersionUnsupported {
                found: v(0, 0, 0),
                floor: v(0, 0, 1),
            },
            "pgvector_version_unsupported",
        ),
        (
            UnmetReason::RoleOverprivileged {
                attribute: "superuser",
            },
            "role_overprivileged",
        ),
        (
            UnmetReason::RoleOwnsRelation { table: s() },
            "role_owns_relation",
        ),
        (UnmetReason::RoleMembership { role: s() }, "role_membership"),
        (
            UnmetReason::RoleSchemaCreate { schema: s() },
            "role_schema_create",
        ),
        (UnmetReason::RoleDatabaseCreate, "role_database_create"),
        (
            UnmetReason::SchemaOwnerMismatch {
                schema: s(),
                owner: s(),
            },
            "schema_owner_mismatch",
        ),
        (
            UnmetReason::DurabilityOff {
                setting: "fsync",
                value: s(),
            },
            "durability_off",
        ),
        (UnmetReason::RlsNotForced { table: s() }, "rls_not_forced"),
        (
            UnmetReason::RlsManifestMismatch {
                missing: Vec::new(),
                extra: Vec::new(),
            },
            "rls_manifest_mismatch",
        ),
        (UnmetReason::TransportUnencrypted, "transport_unencrypted"),
        (
            UnmetReason::TransportUnauthenticated { reason: "" },
            "transport_unauthenticated",
        ),
        (
            UnmetReason::EncodingUnsupported { found: s() },
            "encoding_unsupported",
        ),
        (UnmetReason::SchemaMissing, "schema_missing"),
        (
            UnmetReason::SchemaPendingMigrations { count: 1 },
            "schema_pending_migrations",
        ),
        (
            UnmetReason::SchemaNewerThanBinary {
                found: 2,
                expected: 1,
            },
            "schema_newer_than_binary",
        ),
        (UnmetReason::Unreachable { detail: "" }, "unreachable"),
        (UnmetReason::AuthFailed { detail: "" }, "auth_failed"),
        (UnmetReason::ConnectDenied { detail: "" }, "connect_denied"),
        (
            UnmetReason::PasswordEncryptionWeak { found: s() },
            "password_encryption_weak",
        ),
        (
            UnmetReason::ParameterLoggingOn {
                setting: "log_parameter_max_length",
                value: s(),
            },
            "parameter_logging_on",
        ),
        (
            UnmetReason::UnexpectedNotApplicable,
            "unexpected_not_applicable",
        ),
    ];
    for (reason, code) in cases {
        assert_eq!(reason.code(), code);
    }
}

#[test]
fn each_guidance_the_spec_states_carries_its_phrases() {
    let cases: [(UnmetReason, &[&str]); 5] = [
        (UnmetReason::PgvectorMissing, &["CREATE EXTENSION vector"]),
        (UnmetReason::SchemaMissing, &["run mnemra init"]),
        (
            UnmetReason::SchemaPendingMigrations { count: 1 },
            &["mnemra init --dry-run", "then mnemra init"],
        ),
        (
            UnmetReason::SchemaNewerThanBinary {
                found: 2,
                expected: 1,
            },
            &[
                "run the newer binary",
                "restore the pre-migration backup",
                "no downgrade path",
            ],
        ),
        (
            UnmetReason::TransportUnauthenticated {
                reason: "socket_directory_writable",
            },
            &["socket directory", "no group and no other write bit"],
        ),
    ];
    for (reason, phrases) in cases {
        let guidance = reason.guidance().unwrap_or_default();
        for phrase in phrases {
            assert!(
                guidance.contains(phrase),
                "{}: {guidance:?} lacks {phrase:?}",
                reason.code()
            );
        }
    }
}

/// `decide` never asks for the report-role check; if it did, it would not get a
/// permitted `not_applicable`.
#[test]
fn the_unchecked_report_role_arm_is_unverifiable() {
    let status = clause_status(Clause::ReportRole, &session(), &requirements(&ONE_KEY));
    assert!(
        matches!(status, ClauseStatus::Unverifiable { .. }),
        "{status:?}"
    );
}

// --- R-0117-j, XFAIL -------------------------------------------------------

#[test]
fn obligations_are_twelve_numbered_items_under_the_stated_heading() {
    let mut lines = OBLIGATIONS.lines();
    assert_eq!(
        lines.next(),
        Some("Not verified by mnemra \u{2014} the operator's")
    );
    let items: Vec<&str> = lines.collect();
    assert_eq!(items.len(), 12, "{items:?}");
    for (index, item) in items.iter().enumerate() {
        let number = format!("{}. ", index + 1);
        assert!(
            item.strip_prefix(&number)
                .is_some_and(|text| !text.is_empty()),
            "item {item:?} is not numbered {number:?}"
        );
    }
}

#[test]
fn the_obligations_text_is_exactly_this() {
    assert_eq!(
        OBLIGATIONS,
        concat!(
            "Not verified by mnemra \u{2014} the operator's\n",
            "1. The instance's data directory is on persistent storage, never a container's writable layer or a temporary directory; local or network-backed is your choice.\n",
            "2. Backups and point-in-time recovery are NOT VERIFIED BY MNEMRA, including a verified restore before any migration; restore-from-backup is the only way back after mnemra init.\n",
            "3. The supply chain of the PostgreSQL and pgvector install: OS packages from the distribution's or PostgreSQL's signed repositories, or an image pinned by digest. mnemra verifies nothing about the binaries it talks to.\n",
            "4. max_connections is at least twice mnemra's pool size (default 8), plus 1 for the check's dedicated connection, plus superuser_reserved_connections, plus your own sessions, and 1 more while mnemra init runs.\n",
            "5. The owner credential is unreachable from the serving uid: with peer authentication the ident map maps the host's OS user to the serving role and not to the owner role, and no other OS user to either; no copy of the owner password file is readable by the serving uid.\n",
            "6. pg_hba.conf grants the two roles peer on the socket or scram-sha-256 under hostssl only, never trust, password or md5, and has no host or hostnossl line for them.\n",
            "7. Existing role passwords are SCRAM: set or reset them through \\password after password_encryption = scram-sha-256.\n",
            "8. listen_addresses and the firewall expose the instance only to the hosts that need it.\n",
            "9. The TLS server certificate's expiry and the CA's rotation, with mnemra's sslrootcert updated before the old CA expires.\n",
            "10. PostgreSQL minor-version patching; mnemra reports not ready when its version floor moves ahead of the instance.\n",
            "11. Disk-full protection, and WAL archiving or retention on the instance's volume.\n",
            "12. The server log is treated as content-bearing unless log_error_verbosity = terse: at the default verbosity a constraint violation logs the failing row's values; set terse, or control access to and retention of the log.",
        )
    );
}

#[test]
fn the_expected_failure_list_is_empty_until_an_entry_lands() {
    assert_eq!(EXPECTED_FAILURES, &[] as &[ExpectedFailure]);
}

// --- R-0118-f, R-0119-g ----------------------------------------------------

const SERVING: Duration = Duration::from_secs(30);

fn all_met() -> Vec<ClauseResult> {
    Clause::R0117
        .into_iter()
        .map(|clause| ClauseResult {
            clause,
            status: ClauseStatus::Met,
        })
        .collect()
}

fn status_of(results: &[ClauseResult], age: Duration, gate: Gate, owner: bool) -> u16 {
    ready_status(&ReadinessInputs {
        last_check: Some(CompletedCheck { results, age }),
        current_interval: SERVING,
        gate,
        owner_credential_present: owner,
    })
}

fn gates() -> Vec<Gate> {
    std::iter::once(Gate::Open)
        .chain(GateReason::ALL.into_iter().map(Gate::Closed))
        .collect()
}

#[test]
fn the_gate_reasons_are_the_closed_set() {
    let names: Vec<&str> = GateReason::ALL
        .into_iter()
        .map(GateReason::as_str)
        .collect();
    assert_eq!(names, ["starting", "draining", "builtin_init_failed"]);
}

/// Every status for every clause, against every freshness, gate and owner
/// credential combination.
#[test]
fn status_is_200_iff_clauses_hold_and_fresh_and_gate_open_and_no_owner_credential() {
    let statuses = [
        ClauseStatus::Met,
        unmet(UnmetReason::RoleDatabaseCreate),
        unverifiable("fsync"),
        not_applicable(),
    ];
    let bound = Duration::from_secs(70);
    let ages = [(bound, true), (bound + Duration::from_millis(1), false)];
    let gates = gates();
    let mut results = all_met();
    let clauses = results.len() as u32;
    let mut ready = 0_u32;
    for combination in 0..4_u32.pow(clauses) {
        let mut hold = true;
        for (index, result) in results.iter_mut().enumerate() {
            let digit = ((combination >> (2 * index)) & 3) as usize;
            result.status.clone_from(&statuses[digit]);
            hold &= digit == 0 || (digit == 3 && result.clause == Clause::E);
        }
        for (age, fresh) in ages {
            for &gate in &gates {
                for owner in [false, true] {
                    let want = if hold && fresh && gate == Gate::Open && !owner {
                        200
                    } else {
                        503
                    };
                    let got = status_of(&results, age, gate, owner);
                    assert_eq!(
                        got, want,
                        "{results:?} age={age:?} gate={gate:?} owner={owner}"
                    );
                    ready += u32::from(got == 200);
                }
            }
        }
    }
    // All met, and R-0117-e not_applicable: the two ready combinations.
    assert_eq!(ready, 2);
}

/// The pinned seed for the embedded-era defect: `200` for a report that is down.
#[test]
fn a_report_with_every_clause_down_is_503() {
    let mut results = all_met();
    for result in &mut results {
        result.status = unmet(UnmetReason::RoleDatabaseCreate);
    }
    assert_eq!(status_of(&results, Duration::ZERO, Gate::Open, false), 503);
}

#[test]
fn not_applicable_elsewhere_is_judged_unexpected() {
    for clause in Clause::R0117.into_iter().filter(|c| *c != Clause::E) {
        let seeded = ClauseResult {
            clause,
            status: not_applicable(),
        };
        assert_eq!(
            seeded.judged().status,
            unmet(UnmetReason::UnexpectedNotApplicable),
            "{clause:?}"
        );
        let mut results = all_met();
        for result in results.iter_mut().filter(|r| r.clause == clause) {
            result.status = not_applicable();
        }
        assert_eq!(status_of(&results, Duration::ZERO, Gate::Open, false), 503);
    }
}

#[test]
fn not_applicable_is_kept_on_the_two_permitted_clauses() {
    for clause in [Clause::E, Clause::ReportRole] {
        let result = ClauseResult {
            clause,
            status: not_applicable(),
        };
        assert_eq!(result.clone().judged(), result);
    }
}

#[test]
fn the_report_role_check_may_be_absent_or_not_applicable_but_not_unmet() {
    for seeded in [
        unmet(UnmetReason::RoleDatabaseCreate),
        unverifiable("report_role"),
    ] {
        let mut results = all_met();
        results.push(ClauseResult {
            clause: Clause::ReportRole,
            status: not_applicable(),
        });
        assert_eq!(status_of(&results, Duration::ZERO, Gate::Open, false), 200);
        for result in results
            .iter_mut()
            .filter(|r| r.clause == Clause::ReportRole)
        {
            result.status.clone_from(&seeded);
        }
        assert_eq!(
            status_of(&results, Duration::ZERO, Gate::Open, false),
            503,
            "{seeded:?}"
        );
    }
}

#[test]
fn a_report_lacking_any_hard_clause_is_503() {
    assert_eq!(status_of(&[], Duration::ZERO, Gate::Open, false), 503);
    for clause in Clause::R0117 {
        let mut results = all_met();
        results.retain(|r| r.clause != clause);
        assert_eq!(
            status_of(&results, Duration::ZERO, Gate::Open, false),
            503,
            "{clause:?}"
        );
    }
}

#[test]
fn no_completed_check_is_503() {
    let status = ready_status(&ReadinessInputs {
        last_check: None,
        current_interval: SERVING,
        gate: Gate::Open,
        owner_credential_present: false,
    });
    assert_eq!(status, 503);
}

#[test]
fn the_staleness_bound_follows_the_current_interval() {
    let results = all_met();
    for (interval, bound) in [(1, 12), (30, 70), (300, 610)] {
        let at = |age| {
            ready_status(&ReadinessInputs {
                last_check: Some(CompletedCheck {
                    results: &results,
                    age,
                }),
                current_interval: Duration::from_secs(interval),
                gate: Gate::Open,
                owner_credential_present: false,
            })
        };
        assert_eq!(at(Duration::from_secs(bound)), 200);
        assert_eq!(
            at(Duration::from_secs(bound) + Duration::from_nanos(1)),
            503
        );
    }
}

#[test]
fn the_staleness_interval_is_clamped_to_the_backoff_cap() {
    let results = all_met();
    for interval in [
        Duration::from_secs(301),
        Duration::from_secs(3600),
        Duration::MAX,
    ] {
        for (age, want) in [
            (Duration::from_secs(610), 200),
            (Duration::from_secs(611), 503),
            (Duration::MAX, 503),
        ] {
            let status = ready_status(&ReadinessInputs {
                last_check: Some(CompletedCheck {
                    results: &results,
                    age,
                }),
                current_interval: interval,
                gate: Gate::Open,
                owner_credential_present: false,
            });
            assert_eq!(status, want, "interval={interval:?} age={age:?}");
        }
    }
}

// --- R-0120-c (7): keys, reconciliation, coverage major --------------------

const KEYS_ONE: &str = r#"[{"major":16,"floor":160010}]"#;
const KEYS_TWO: &str = r#"[{"major":16,"floor":160010},{"major":17,"floor":170004}]"#;

fn report(run: RunKind, server_version_num: u32) -> RunReport {
    RunReport {
        run,
        reference: "image@sha256:seed".to_owned(),
        server_version_num,
    }
}

fn complete() -> Vec<RunReport> {
    vec![
        report(RunKind::Chain, 160_010),
        report(RunKind::FreshMachine, 160_010),
        report(RunKind::Chain, 170_004),
        report(RunKind::FreshMachine, 170_004),
    ]
}

/// The reconciliation through the one entry function: exit `1` and exactly
/// these failures, one per line.
#[track_caller]
fn assert_reconcile(keys_output: Option<&str>, reports: &[RunReport], failures: &[ReportFailure]) {
    let outcome = report_command(ReportCommand::Reconcile {
        keys_output,
        reports,
    });
    let lines: Vec<String> = failures.iter().map(ToString::to_string).collect();
    assert_eq!(outcome.report, lines.join("\n"));
    assert_eq!(outcome.exit_status, 1);
}

fn missing(major: u32, run: RunKind) -> ReportFailure {
    ReportFailure::RunReportMissing { major, run }
}

#[test]
fn keys_command_writes_every_key_with_its_floor_in_ascending_order() {
    let outcome = report_command(ReportCommand::Keys { table: &TWO_KEYS });
    assert_eq!(outcome.exit_status, 0);
    assert_eq!(outcome.report, KEYS_TWO);
}

#[test]
fn keys_command_over_an_empty_table_is_table_keys_unavailable() {
    const EMPTY: SupportTable = SupportTable {
        majors: &[],
        pgvector_floor: v(0, 8, 7),
    };
    let outcome = report_command(ReportCommand::Keys { table: &EMPTY });
    assert_eq!(outcome.exit_status, 1);
    assert_eq!(
        outcome.report,
        ReportFailure::TableKeysUnavailable(KeysProblem::NoKey).to_string()
    );
}

#[test]
fn reconcile_passes_with_both_reports_for_every_key() {
    let outcome = report_command(ReportCommand::Reconcile {
        keys_output: Some(KEYS_TWO),
        reports: &complete(),
    });
    assert_eq!(outcome.exit_status, 0, "{}", outcome.report);
    assert_eq!(reconcile(TWO_KEYS.majors, &complete()), Vec::new());
}

#[test]
fn reconcile_with_absent_or_empty_keys_output_is_table_keys_unavailable() {
    for (keys, problem) in [
        (None, KeysProblem::Absent),
        (Some(""), KeysProblem::Absent),
        (Some("[]"), KeysProblem::NoKey),
    ] {
        assert_reconcile(
            keys,
            &complete(),
            &[ReportFailure::TableKeysUnavailable(problem)],
        );
    }
}

#[test]
fn reconcile_with_unparseable_keys_output_is_table_keys_unavailable() {
    for keys in ["16", "[16]", r#"[{"major":16}]"#, "[", "null"] {
        let outcome = report_command(ReportCommand::Reconcile {
            keys_output: Some(keys),
            reports: &complete(),
        });
        assert_eq!(outcome.exit_status, 1, "{keys}");
        assert!(
            outcome
                .report
                .starts_with("table_keys_unavailable { unparseable"),
            "{keys}: {}",
            outcome.report
        );
    }
}

#[test]
fn reconcile_names_the_key_with_no_chain_report() {
    let mut reports = complete();
    reports.retain(|r| !(r.run == RunKind::Chain && r.server_version_num == 170_004));
    assert_reconcile(Some(KEYS_TWO), &reports, &[missing(17, RunKind::Chain)]);
}

#[test]
fn reconcile_names_the_key_with_no_fresh_machine_report() {
    let mut reports = complete();
    reports.retain(|r| !(r.run == RunKind::FreshMachine && r.server_version_num == 160_010));
    assert_reconcile(
        Some(KEYS_TWO),
        &reports,
        &[missing(16, RunKind::FreshMachine)],
    );
}

#[test]
fn reconcile_refuses_a_report_whose_major_is_not_a_key() {
    let mut reports = complete();
    reports.push(report(RunKind::Chain, 150_004));
    assert_reconcile(
        Some(KEYS_TWO),
        &reports,
        &[ReportFailure::RunMajorNotSupported {
            major: 15,
            run: RunKind::Chain,
        }],
    );
}

#[test]
fn reconcile_refuses_two_reports_of_one_kind_for_one_major() {
    let mut reports = complete();
    reports.push(report(RunKind::Chain, 160_011));
    assert_reconcile(
        Some(KEYS_TWO),
        &reports,
        &[ReportFailure::DuplicateRunReport {
            major: 16,
            run: RunKind::Chain,
        }],
    );
}

#[test]
fn reconcile_with_no_report_at_all_says_so_and_names_every_gap() {
    assert_reconcile(
        Some(KEYS_ONE),
        &[],
        &[
            ReportFailure::NoRunReport,
            missing(16, RunKind::Chain),
            missing(16, RunKind::FreshMachine),
        ],
    );
}

#[test]
fn reconcile_reads_the_servers_version_and_never_the_reference_tag() {
    let mut reports = vec![
        report(RunKind::Chain, 160_010),
        report(RunKind::FreshMachine, 160_010),
    ];
    for r in &mut reports {
        r.reference = "image:pg17@sha256:seed".to_owned();
    }
    assert_eq!(reconcile(ONE_KEY.majors, &reports), Vec::new());
}

#[test]
fn coverage_on_the_highest_key_passes() {
    let outcome = report_command(ReportCommand::CoverageMajor {
        keys_output: Some(KEYS_TWO),
        server_version_num: 170_004,
    });
    assert_eq!(outcome.exit_status, 0, "{}", outcome.report);
}

#[test]
fn coverage_below_the_highest_of_two_keys_is_not_highest() {
    let failure = ReportFailure::CoverageMajorNotHighest {
        found: 16,
        highest: 17,
    };
    assert_eq!(
        coverage_on_highest(TWO_KEYS.majors, 160_010),
        Some(failure.clone())
    );
    let outcome = report_command(ReportCommand::CoverageMajor {
        keys_output: Some(KEYS_TWO),
        server_version_num: 160_010,
    });
    assert_eq!(outcome.exit_status, 1);
    assert_eq!(outcome.report, failure.to_string());
}

#[test]
fn coverage_without_usable_keys_is_table_keys_unavailable() {
    let outcome = report_command(ReportCommand::CoverageMajor {
        keys_output: None,
        server_version_num: 170_004,
    });
    assert_eq!(outcome.exit_status, 1);
    assert_eq!(
        outcome.report,
        ReportFailure::TableKeysUnavailable(KeysProblem::Absent).to_string()
    );
}

#[test]
fn reconcile_failure_names_are_the_spec_names() {
    assert_eq!(
        missing(16, RunKind::FreshMachine).to_string(),
        "run_report_missing { major: 16, run: fresh-machine }"
    );
    assert_eq!(
        ReportFailure::RunMajorNotSupported {
            major: 15,
            run: RunKind::Chain
        }
        .to_string(),
        "run_major_not_supported { major: 15, run: chain }"
    );
    assert_eq!(
        ReportFailure::CoverageMajorNotHighest {
            found: 16,
            highest: 17
        }
        .to_string(),
        "coverage_major_not_highest { found: 16, highest: 17 }"
    );
}
