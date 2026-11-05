//! Two-phase commit against a live PostgreSQL, not just rendered SQL.
//!
//! The catalog's unit tests prove the statements render for six engines;
//! these prove PostgreSQL accepts them and behaves. One test walks the
//! durable coordinator log -- DDL, upsert-driven state transitions and the
//! indoubt recovery scan -- which works on any server. The other drives the
//! engine-native protocol end to end: two branches `PREPARE TRANSACTION`d on
//! separate connections stay in `pg_prepared_xacts` after the sessions go
//! away, the recovery scan reports the global transaction, `COMMIT PREPARED`
//! makes one branch durable while `ROLLBACK PREPARED` discards the other, and
//! the scan quiets down once the coordinator records the decision.
//!
//! They run when `LINDA_TEST_POSTGRES_URL` is set (the CI multi-database step
//! does, against a service initialized with `max_prepared_transactions`), and
//! no-op otherwise -- including servers that still ship with prepared
//! transactions disabled, so a stock local PostgreSQL degrades to a loud skip
//! instead of a failure.
#![cfg(feature = "postgres")]

use linda_starter_data::{
    sqlx, BuiltQuery, PostgresDatabase, SqlDialect, SqlValue, XaBranchState,
    XaGlobalTransactionRecord, XaTwoPhaseSqlCatalog,
};

fn unique_name(prefix: &str) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after Unix epoch")
        .as_nanos();
    format!("{prefix}_{nanos}")
}

fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after Unix epoch")
        .as_millis() as i64
}

/// Binds a catalog-built query's parameters the way the engine driver would.
async fn execute_built(pool: &sqlx::PgPool, built: &BuiltQuery) -> Result<u64, sqlx::Error> {
    let mut query = sqlx::query::<sqlx::Postgres>(&built.sql);
    for value in &built.params {
        query = match value {
            SqlValue::Text(text) => query.bind(text.clone()),
            SqlValue::Int64(number) => query.bind(*number),
            SqlValue::Bool(flag) => query.bind(*flag),
            SqlValue::Float64(number) => query.bind(*number),
            SqlValue::Bytes(bytes) => query.bind(bytes.clone()),
            SqlValue::Json(json) => query.bind(json.clone()),
            SqlValue::Null => query.bind(Option::<String>::None),
        };
    }
    Ok(query.execute(pool).await?.rows_affected())
}

/// Whether the server allows `PREPARE TRANSACTION` at all.
async fn prepared_transactions_capacity(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar::<_, i64>(
        "SELECT setting::bigint FROM pg_settings WHERE name = 'max_prepared_transactions'",
    )
    .fetch_one(pool)
    .await
    .expect("max_prepared_transactions is a stable pg_settings row")
}

#[tokio::test]
async fn coordinator_log_walks_states_and_scans_indoubt_on_postgres() {
    let Ok(database_url) = std::env::var("LINDA_TEST_POSTGRES_URL") else {
        return;
    };
    let database = PostgresDatabase::connect(&database_url, 2)
        .await
        .expect("connect to PostgreSQL test service");
    let pool = database.pool();

    let table = unique_name("linda_xa_coord");
    let global_xid = format!("gx-{}", unique_name("walk"));

    let ddl = XaTwoPhaseSqlCatalog::create_coordinator_table_ddl(SqlDialect::Postgres, &table)
        .expect("PostgreSQL coordinator DDL renders");
    sqlx::query(&ddl)
        .execute(pool)
        .await
        .expect("PostgreSQL accepts the coordinator DDL");

    let record = |state, deadline| XaGlobalTransactionRecord {
        global_xid: global_xid.clone(),
        tenant_id: "acme-bank".to_owned(),
        participant_shards_csv: "shard-01,shard-04".to_owned(),
        state,
        coordinator_node: "ci-runner-1".to_owned(),
        deadline_millis: deadline,
    };
    let upsert = |state, deadline| {
        XaTwoPhaseSqlCatalog::upsert_global_tx_sql(
            SqlDialect::Postgres,
            &table,
            &record(state, deadline),
            now_millis(),
        )
        .expect("PostgreSQL upsert renders")
    };

    let now = now_millis();
    // PREPARING -> PREPARED -> COMMITTED, each upsert updating the same row.
    for built in [
        upsert(XaBranchState::Preparing, now + 60_000),
        upsert(XaBranchState::Prepared, now + 60_000),
    ] {
        assert_eq!(
            execute_built(pool, &built).await.expect("upsert runs"),
            1,
            "the coordinator upsert must affect exactly one row"
        );
    }

    let scan = |now| {
        XaTwoPhaseSqlCatalog::select_indoubt_prepared_transactions_sql(
            SqlDialect::Postgres,
            &table,
            now,
        )
        .expect("indoubt scan renders")
    };

    // A PREPARED transaction whose deadline has not passed needs no recovery.
    let (sql, params) = {
        let built = scan(now);
        (built.sql.clone(), built.params.clone())
    };
    let future: Vec<(String, String, i64)> = sqlx::query_as::<_, (String, String, i64)>(&sql)
        .bind(match &params[0] {
            SqlValue::Text(t) => t.clone(),
            _ => unreachable!("the scan binds the state as text"),
        })
        .bind(match &params[1] {
            SqlValue::Int64(n) => *n,
            _ => unreachable!("the scan binds the deadline as an integer"),
        })
        .fetch_all(pool)
        .await
        .expect("indoubt scan runs");
    assert!(
        future.is_empty(),
        "a PREPARED transaction before its deadline must not be reported"
    );

    // The same record past its deadline is exactly what recovery needs.
    assert_eq!(
        execute_built(pool, &upsert(XaBranchState::Prepared, now - 1))
            .await
            .expect("deadline passes"),
        1
    );
    let (sql, params) = {
        let built = scan(now);
        (built.sql.clone(), built.params.clone())
    };
    let expired: Vec<(String, String, i64)> = sqlx::query_as::<_, (String, String, i64)>(&sql)
        .bind(match &params[0] {
            SqlValue::Text(t) => t.clone(),
            _ => unreachable!("the scan binds the state as text"),
        })
        .bind(match &params[1] {
            SqlValue::Int64(n) => *n,
            _ => unreachable!("the scan binds the deadline as an integer"),
        })
        .fetch_all(pool)
        .await
        .expect("indoubt scan runs");
    assert_eq!(
        expired.len(),
        1,
        "the expired global transaction is reported"
    );
    assert_eq!(expired[0].0, global_xid);
    assert_eq!(expired[0].1, "shard-01,shard-04");

    // The decision quiets the scan and leaves exactly one row behind.
    assert_eq!(
        execute_built(pool, &upsert(XaBranchState::Committed, now - 1))
            .await
            .expect("final upsert runs"),
        1
    );
    let rows: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM {} WHERE \"xa_state\" = 'COMMITTED'",
        table
    ))
    .fetch_one(pool)
    .await
    .expect("coordinator row count");
    assert_eq!(rows, 1, "the upserts must update one row in place");

    sqlx::query(&format!("DROP TABLE {table}"))
        .execute(pool)
        .await
        .expect("clean up the coordinator table");
}

#[tokio::test]
async fn native_two_phase_commit_preparess_decides_and_recovers_on_postgres() {
    let Ok(database_url) = std::env::var("LINDA_TEST_POSTGRES_URL") else {
        return;
    };
    let database = PostgresDatabase::connect(&database_url, 4)
        .await
        .expect("connect to PostgreSQL test service");
    let pool = database.pool().clone();

    if prepared_transactions_capacity(&pool).await == 0 {
        eprintln!(
            "skipping: the PostgreSQL server has max_prepared_transactions = 0; \
             start it with `-c max_prepared_transactions=16` (or \
             POSTGRES_INITDB_ARGS=\"--c max_prepared_transactions=16\") to run this test"
        );
        return;
    }

    let stamp = unique_name("t");
    let coordinator = format!("linda_xa_coord_{stamp}");
    let branch_a = format!("linda_xa_a_{stamp}");
    let branch_b = format!("linda_xa_b_{stamp}");
    let xid_a = format!("xa-{stamp}-a");
    let xid_b = format!("xa-{stamp}-b");
    let global_xid = format!("gx-{stamp}");

    let ddl =
        XaTwoPhaseSqlCatalog::create_coordinator_table_ddl(SqlDialect::Postgres, &coordinator)
            .expect("coordinator DDL renders");
    sqlx::query(&ddl)
        .execute(&pool)
        .await
        .expect("PostgreSQL accepts the coordinator DDL");
    for branch in [&branch_a, &branch_b] {
        sqlx::query(&format!(
            "CREATE TABLE {branch} (id BIGINT PRIMARY KEY, label TEXT NOT NULL)"
        ))
        .execute(&pool)
        .await
        .expect("business table for the branch");
    }

    let record = |state| XaGlobalTransactionRecord {
        global_xid: global_xid.clone(),
        tenant_id: "acme-bank".to_owned(),
        participant_shards_csv: format!("{xid_a},{xid_b}"),
        state,
        coordinator_node: "ci-runner-1".to_owned(),
        deadline_millis: now_millis() - 1,
    };
    let upsert_state = |state| {
        let built = XaTwoPhaseSqlCatalog::upsert_global_tx_sql(
            SqlDialect::Postgres,
            &coordinator,
            &record(state),
            now_millis(),
        )
        .expect("upsert renders");
        built
    };

    assert_eq!(
        execute_built(&pool, &upsert_state(XaBranchState::Preparing))
            .await
            .expect("PREPARING upsert"),
        1
    );

    // Phase 1: each branch prepares on its own connection, exactly the way a
    // shard coordinator would, using the catalog's statements verbatim.
    let prepare_branch = |table: &str, xid: &str| {
        // A per-call clone: the async block below moves its captures, so a
        // shared borrow of the outer pool would not survive two calls.
        let pool = pool.clone();
        let prepare =
            XaTwoPhaseSqlCatalog::native_prepare_branch_statement(SqlDialect::Postgres, xid)
                .expect("prepare statement renders");
        let table = table.to_owned();
        let xid = xid.to_owned();
        async move {
            let mut connection = pool.acquire().await.expect("dedicated branch connection");
            sqlx::query("BEGIN")
                .execute(&mut *connection)
                .await
                .expect("branch transaction starts");
            sqlx::query(&format!(
                "INSERT INTO {table} (id, label) VALUES (1, 'branch of {xid}')"
            ))
            .execute(&mut *connection)
            .await
            .expect("branch writes its data");
            sqlx::query(&prepare)
                .execute(&mut *connection)
                .await
                .expect("PostgreSQL accepts the catalog's PREPARE TRANSACTION");
        }
    };
    prepare_branch(&branch_a, &xid_a).await;
    prepare_branch(&branch_b, &xid_b).await;

    // The branches are now server-wide indoubt state, outliving their sessions.
    let count_prepared = |gid: &str| {
        let gid = gid.to_owned();
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pg_prepared_xacts WHERE gid = $1")
                .bind(gid)
                .fetch_one(&pool)
                .await
                .expect("pg_prepared_xacts is queryable")
        }
    };
    assert_eq!(count_prepared(&xid_a).await, 1, "branch A is indoubt");
    assert_eq!(count_prepared(&xid_b).await, 1, "branch B is indoubt");

    assert_eq!(
        execute_built(&pool, &upsert_state(XaBranchState::Prepared))
            .await
            .expect("PREPARED upsert"),
        1
    );

    // The recovery scan sees the global transaction as needing a decision.
    let scan = XaTwoPhaseSqlCatalog::select_indoubt_prepared_transactions_sql(
        SqlDialect::Postgres,
        &coordinator,
        now_millis(),
    )
    .expect("indoubt scan renders");
    let scan_sql = scan.sql.clone();
    let scan_state = match &scan.params[0] {
        SqlValue::Text(t) => t.clone(),
        _ => unreachable!("the scan binds the state as text"),
    };
    let scan_deadline = match &scan.params[1] {
        SqlValue::Int64(n) => *n,
        _ => unreachable!("the scan binds the deadline as an integer"),
    };
    let pending: Vec<String> = sqlx::query_scalar(&scan_sql)
        .bind(scan_state)
        .bind(scan_deadline)
        .fetch_all(&pool)
        .await
        .expect("indoubt scan runs");
    assert_eq!(pending, vec![global_xid.clone()]);

    // Phase 2: the coordinator commits one branch and aborts the other, both
    // through the catalog's engine-native statements.
    let commit_a =
        XaTwoPhaseSqlCatalog::native_commit_prepared_statement(SqlDialect::Postgres, &xid_a)
            .expect("commit statement renders");
    let rollback_b =
        XaTwoPhaseSqlCatalog::native_rollback_prepared_statement(SqlDialect::Postgres, &xid_b)
            .expect("rollback statement renders");
    sqlx::query(&commit_a)
        .execute(&pool)
        .await
        .expect("PostgreSQL accepts the catalog's COMMIT PREPARED");
    sqlx::query(&rollback_b)
        .execute(&pool)
        .await
        .expect("PostgreSQL accepts the catalog's ROLLBACK PREPARED");

    assert_eq!(count_prepared(&xid_a).await, 0, "branch A left indoubt");
    assert_eq!(count_prepared(&xid_b).await, 0, "branch B left indoubt");

    let committed: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {branch_a}"))
        .fetch_one(&pool)
        .await
        .expect("committed branch is queryable");
    let aborted: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {branch_b}"))
        .fetch_one(&pool)
        .await
        .expect("aborted branch is queryable");
    assert_eq!(
        committed, 1,
        "COMMIT PREPARED made branch A's write durable"
    );
    assert_eq!(aborted, 0, "ROLLBACK PREPARED discarded branch B's write");

    assert_eq!(
        execute_built(&pool, &upsert_state(XaBranchState::Committed))
            .await
            .expect("COMMITTED upsert"),
        1
    );
    let scan = XaTwoPhaseSqlCatalog::select_indoubt_prepared_transactions_sql(
        SqlDialect::Postgres,
        &coordinator,
        now_millis(),
    )
    .expect("indoubt scan renders");
    let scan_sql = scan.sql.clone();
    let scan_state = match &scan.params[0] {
        SqlValue::Text(t) => t.clone(),
        _ => unreachable!("the scan binds the state as text"),
    };
    let scan_deadline = match &scan.params[1] {
        SqlValue::Int64(n) => *n,
        _ => unreachable!("the scan binds the deadline as an integer"),
    };
    let pending: Vec<String> = sqlx::query_scalar(&scan_sql)
        .bind(scan_state)
        .bind(scan_deadline)
        .fetch_all(&pool)
        .await
        .expect("indoubt scan runs");
    assert!(
        pending.is_empty(),
        "a decided global transaction needs no recovery"
    );

    for table in [&coordinator, &branch_a, &branch_b] {
        sqlx::query(&format!("DROP TABLE {table}"))
            .execute(&pool)
            .await
            .expect("clean up the two-phase tables");
    }
}
