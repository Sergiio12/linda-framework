//! Native `sqlx` column-mapped relational repositories (`PostgresRelationalRepository`,
//! `MySqlRelationalRepository`, `MariaDbRelationalRepository`) and async wire-driver
//! repository (`WireRelationalRepository`) for MSSQL (`tiberius`) and Oracle (`oracle`).

use crate::dialect::SqlDialect;
use crate::query_builder::{BuiltQuery, SqlValue};
use crate::relational::{RelationalPlanner, RelationalRecordContract, RelationalRow};
// Only the column mappings below read the kind (Postgres, MySQL and MariaDB
// rows); with none of those features on, the import would dangle and trip
// `-D warnings`.
#[cfg(any(feature = "postgres", feature = "mysql", feature = "mariadb"))]
use crate::relational::SqlColumnKind;
use crate::repository::{Entity, Page, PageRequest, Repository, RepositoryError};
use async_trait::async_trait;
use std::marker::PhantomData;

/// Asynchronous SQL wire-driver execution port allowing `tiberius` (MSSQL TDS) and
/// `oracle`/`sibyl` (Oracle Net8/ODPI-C) clients to back [`WireRelationalRepository`].
#[async_trait]
pub trait AsyncSqlWireDriver: Send + Sync {
    /// Target [`SqlDialect`] (`SqlDialect::Mssql`, `SqlDialect::Oracle`, etc.).
    fn dialect(&self) -> SqlDialect;

    /// Executes a parameterized `SELECT` query and returns decoded [`RelationalRow`]s.
    async fn query_rows(&self, query: &BuiltQuery) -> Result<Vec<RelationalRow>, RepositoryError>;

    /// Executes a parameterized `SELECT COUNT(*)` query and returns the row count.
    async fn query_count(&self, sql: &str) -> Result<usize, RepositoryError>;

    /// Executes a parameterized `INSERT`/`UPSERT`/`MERGE`/`DELETE`, returning affected rows.
    async fn execute(&self, query: &BuiltQuery) -> Result<u64, RepositoryError>;
}

/// Column-mapped [`Repository`] backed by any [`AsyncSqlWireDriver`] (such as MSSQL
/// `tiberius` or Oracle `oracle`/`sibyl`).
#[derive(Clone)]
pub struct WireRelationalRepository<R, Id, D>
where
    R: RelationalRecordContract + Entity<Id>,
    D: AsyncSqlWireDriver,
{
    driver: D,
    planner: RelationalPlanner<R>,
    _id: PhantomData<fn() -> Id>,
}

impl<R, Id, D> WireRelationalRepository<R, Id, D>
where
    R: RelationalRecordContract + Entity<Id>,
    D: AsyncSqlWireDriver,
{
    /// Creates a validated relational repository over `driver`.
    pub fn new(driver: D) -> Result<Self, RepositoryError> {
        let planner = RelationalPlanner::<R>::new(driver.dialect())
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        Ok(Self {
            driver,
            planner,
            _id: PhantomData,
        })
    }

    /// Underlying [`RelationalPlanner`].
    pub const fn planner(&self) -> &RelationalPlanner<R> {
        &self.planner
    }
}

#[async_trait]
impl<R, Id, D> Repository<R, Id> for WireRelationalRepository<R, Id, D>
where
    R: RelationalRecordContract + Entity<Id> + Clone,
    Id: Clone + Send + Sync + Into<SqlValue> + 'static,
    D: AsyncSqlWireDriver,
{
    async fn find_by_id(&self, id: &Id) -> Result<Option<R>, RepositoryError> {
        let q = self
            .planner
            .plan_find_by_id(id.clone().into())
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        let rows = self.driver.query_rows(&q).await?;
        match rows.into_iter().next() {
            Some(row) => R::from_relational_row(&row)
                .map(Some)
                .map_err(|e| RepositoryError::Storage(e.to_string())),
            None => Ok(None),
        }
    }

    async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let q = self
            .planner
            .plan_exists_by_id(id.clone().into())
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        let rows = self.driver.query_rows(&q).await?;
        Ok(!rows.is_empty())
    }

    async fn find_all(&self) -> Result<Vec<R>, RepositoryError> {
        let q = self
            .planner
            .plan_find_all()
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        let rows = self.driver.query_rows(&q).await?;
        rows.iter()
            .map(|r| R::from_relational_row(r).map_err(|e| RepositoryError::Storage(e.to_string())))
            .collect()
    }

    async fn find_page(&self, request: PageRequest) -> Result<Page<R>, RepositoryError> {
        let total = self.count().await?;
        let q = self
            .planner
            .plan_find_page(request.offset(), request.limit())
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        let rows = self.driver.query_rows(&q).await?;
        let items = rows
            .iter()
            .map(|r| R::from_relational_row(r).map_err(|e| RepositoryError::Storage(e.to_string())))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            items,
            total,
            offset: request.offset(),
            limit: request.limit(),
        })
    }

    async fn count(&self) -> Result<usize, RepositoryError> {
        let sql = self
            .planner
            .plan_count()
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        self.driver.query_count(&sql).await
    }

    async fn save(&self, entity: R) -> Result<R, RepositoryError> {
        let q = self
            .planner
            .plan_upsert(&entity)
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        self.driver.execute(&q).await?;
        Ok(entity)
    }

    async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
        let q = self
            .planner
            .plan_delete_by_id(id.clone().into())
            .map_err(|e| RepositoryError::Storage(e.to_string()))?;
        let affected = self.driver.execute(&q).await?;
        Ok(affected > 0)
    }
}

#[cfg(feature = "postgres")]
mod postgres_impl {
    use super::*;
    use crate::PostgresDatabase;
    use sqlx::postgres::PgRow;
    use sqlx::Row;

    /// Column-mapped [`Repository`] backed directly by a real `sqlx` [`PostgresDatabase`].
    #[derive(Clone)]
    pub struct PostgresRelationalRepository<R, Id>
    where
        R: RelationalRecordContract + Entity<Id>,
    {
        database: PostgresDatabase,
        planner: RelationalPlanner<R>,
        _id: PhantomData<fn() -> Id>,
    }

    impl<R, Id> PostgresRelationalRepository<R, Id>
    where
        R: RelationalRecordContract + Entity<Id>,
    {
        /// Creates a validated PostgreSQL column-mapped repository for an existing table.
        pub fn new(database: PostgresDatabase) -> Result<Self, RepositoryError> {
            let planner = RelationalPlanner::<R>::new(SqlDialect::Postgres)
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(Self {
                database,
                planner,
                _id: PhantomData,
            })
        }

        /// Ensures `R::TABLE_NAME` exists using [`RelationalPlanner::create_table_ddl`].
        pub async fn ensure_table(&self) -> Result<(), RepositoryError> {
            let ddl = self
                .planner
                .create_table_ddl()
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            sqlx::query(&ddl)
                .execute(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(())
        }
    }

    fn bind_pg<'q>(
        mut q: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>,
        params: &'q [SqlValue],
    ) -> sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments> {
        for p in params {
            q = match p {
                SqlValue::Null => q.bind(Option::<String>::None),
                SqlValue::Bool(v) => q.bind(*v),
                SqlValue::Int64(v) => q.bind(*v),
                SqlValue::Float64(v) => q.bind(*v),
                SqlValue::Text(v) | SqlValue::Json(v) => q.bind(v.as_str()),
                SqlValue::Bytes(v) => q.bind(v.as_slice()),
            };
        }
        q
    }

    fn decode_pg_row<R: RelationalRecordContract>(
        pg_row: &PgRow,
        planner: &RelationalPlanner<R>,
    ) -> Result<R, RepositoryError> {
        let mut row = RelationalRow::new();
        for (col_name, kind) in planner.all_column_specs() {
            let val = match kind {
                SqlColumnKind::Int64 => pg_row
                    .try_get::<Option<i64>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Int64)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Float64 => pg_row
                    .try_get::<Option<f64>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Float64)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Bool => pg_row
                    .try_get::<Option<bool>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Bool)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Text => pg_row
                    .try_get::<Option<String>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Text)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Bytes => pg_row
                    .try_get::<Option<Vec<u8>>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Bytes)
                    .unwrap_or(SqlValue::Null),
            };
            row.insert(col_name, val);
        }
        R::from_relational_row(&row).map_err(|e| RepositoryError::Storage(e.to_string()))
    }

    #[async_trait]
    impl<R, Id> Repository<R, Id> for PostgresRelationalRepository<R, Id>
    where
        R: RelationalRecordContract + Entity<Id> + Clone,
        Id: Clone + Send + Sync + Into<SqlValue> + 'static,
    {
        async fn find_by_id(&self, id: &Id) -> Result<Option<R>, RepositoryError> {
            let built = self
                .planner
                .plan_find_by_id(id.clone().into())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let maybe = bind_pg(sqlx::query(&built.sql), &built.params)
                .fetch_optional(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            match maybe {
                Some(r) => decode_pg_row(&r, &self.planner).map(Some),
                None => Ok(None),
            }
        }

        async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
            let built = self
                .planner
                .plan_exists_by_id(id.clone().into())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let maybe = bind_pg(sqlx::query(&built.sql), &built.params)
                .fetch_optional(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(maybe.is_some())
        }

        async fn find_all(&self) -> Result<Vec<R>, RepositoryError> {
            let built = self
                .planner
                .plan_find_all()
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let rows = bind_pg(sqlx::query(&built.sql), &built.params)
                .fetch_all(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            rows.iter()
                .map(|r| decode_pg_row(r, &self.planner))
                .collect()
        }

        async fn find_page(&self, request: PageRequest) -> Result<Page<R>, RepositoryError> {
            let total = self.count().await?;
            let built = self
                .planner
                .plan_find_page(request.offset(), request.limit())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let rows = bind_pg(sqlx::query(&built.sql), &built.params)
                .fetch_all(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let items = rows
                .iter()
                .map(|r| decode_pg_row(r, &self.planner))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Page {
                items,
                total,
                offset: request.offset(),
                limit: request.limit(),
            })
        }

        async fn count(&self) -> Result<usize, RepositoryError> {
            let sql = self
                .planner
                .plan_count()
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let count: i64 = sqlx::query_scalar(&sql)
                .fetch_one(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            usize::try_from(count).map_err(|e| RepositoryError::Storage(e.to_string()))
        }

        async fn save(&self, entity: R) -> Result<R, RepositoryError> {
            let built = self
                .planner
                .plan_upsert(&entity)
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            bind_pg(sqlx::query(&built.sql), &built.params)
                .execute(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(entity)
        }

        async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
            let built = self
                .planner
                .plan_delete_by_id(id.clone().into())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let res = bind_pg(sqlx::query(&built.sql), &built.params)
                .execute(self.database.pool())
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(res.rows_affected() > 0)
        }
    }
}

#[cfg(feature = "postgres")]
pub use postgres_impl::PostgresRelationalRepository;

#[cfg(any(feature = "mysql", feature = "mariadb"))]
mod mysql_impl {
    use super::*;
    use sqlx::mysql::{MySqlPool, MySqlRow};
    use sqlx::Row;

    /// Column-mapped [`Repository`] backed directly by a real `sqlx` MySQL/MariaDB pool.
    #[derive(Clone)]
    pub struct MySqlRelationalRepository<R, Id>
    where
        R: RelationalRecordContract + Entity<Id>,
    {
        pool: MySqlPool,
        planner: RelationalPlanner<R>,
        _id: PhantomData<fn() -> Id>,
    }

    impl<R, Id> MySqlRelationalRepository<R, Id>
    where
        R: RelationalRecordContract + Entity<Id>,
    {
        /// Creates a validated MySQL/MariaDB column-mapped repository over `pool`.
        pub fn from_pool(pool: MySqlPool, dialect: SqlDialect) -> Result<Self, RepositoryError> {
            let planner = RelationalPlanner::<R>::new(dialect)
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(Self {
                pool,
                planner,
                _id: PhantomData,
            })
        }

        #[cfg(feature = "mysql")]
        /// Creates a column-mapped repository from [`crate::MySqlDatabase`].
        pub fn new(database: crate::MySqlDatabase) -> Result<Self, RepositoryError> {
            Self::from_pool(database.pool().clone(), SqlDialect::MySql)
        }

        #[cfg(feature = "mariadb")]
        /// Creates a column-mapped repository from [`crate::MariaDbDatabase`].
        pub fn from_mariadb(database: crate::MariaDbDatabase) -> Result<Self, RepositoryError> {
            Self::from_pool(database.pool().clone(), SqlDialect::MariaDb)
        }

        /// Ensures `R::TABLE_NAME` exists using [`RelationalPlanner::create_table_ddl`].
        pub async fn ensure_table(&self) -> Result<(), RepositoryError> {
            let ddl = self
                .planner
                .create_table_ddl()
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            sqlx::query(&ddl)
                .execute(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(())
        }
    }

    fn bind_mysql<'q>(
        mut q: sqlx::query::Query<'q, sqlx::MySql, sqlx::mysql::MySqlArguments>,
        params: &'q [SqlValue],
    ) -> sqlx::query::Query<'q, sqlx::MySql, sqlx::mysql::MySqlArguments> {
        for p in params {
            q = match p {
                SqlValue::Null => q.bind(Option::<String>::None),
                SqlValue::Bool(v) => q.bind(*v),
                SqlValue::Int64(v) => q.bind(*v),
                SqlValue::Float64(v) => q.bind(*v),
                SqlValue::Text(v) | SqlValue::Json(v) => q.bind(v.as_str()),
                SqlValue::Bytes(v) => q.bind(v.as_slice()),
            };
        }
        q
    }

    fn decode_mysql_row<R: RelationalRecordContract>(
        my_row: &MySqlRow,
        planner: &RelationalPlanner<R>,
    ) -> Result<R, RepositoryError> {
        let mut row = RelationalRow::new();
        for (col_name, kind) in planner.all_column_specs() {
            let val = match kind {
                SqlColumnKind::Int64 => my_row
                    .try_get::<Option<i64>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Int64)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Float64 => my_row
                    .try_get::<Option<f64>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Float64)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Bool => my_row
                    .try_get::<Option<bool>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Bool)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Text => my_row
                    .try_get::<Option<String>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Text)
                    .unwrap_or(SqlValue::Null),
                SqlColumnKind::Bytes => my_row
                    .try_get::<Option<Vec<u8>>, _>(col_name)
                    .map_err(|e| RepositoryError::Storage(e.to_string()))?
                    .map(SqlValue::Bytes)
                    .unwrap_or(SqlValue::Null),
            };
            row.insert(col_name, val);
        }
        R::from_relational_row(&row).map_err(|e| RepositoryError::Storage(e.to_string()))
    }

    #[async_trait]
    impl<R, Id> Repository<R, Id> for MySqlRelationalRepository<R, Id>
    where
        R: RelationalRecordContract + Entity<Id> + Clone,
        Id: Clone + Send + Sync + Into<SqlValue> + 'static,
    {
        async fn find_by_id(&self, id: &Id) -> Result<Option<R>, RepositoryError> {
            let built = self
                .planner
                .plan_find_by_id(id.clone().into())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let maybe = bind_mysql(sqlx::query(&built.sql), &built.params)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            match maybe {
                Some(r) => decode_mysql_row(&r, &self.planner).map(Some),
                None => Ok(None),
            }
        }

        async fn exists_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
            let built = self
                .planner
                .plan_exists_by_id(id.clone().into())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let maybe = bind_mysql(sqlx::query(&built.sql), &built.params)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(maybe.is_some())
        }

        async fn find_all(&self) -> Result<Vec<R>, RepositoryError> {
            let built = self
                .planner
                .plan_find_all()
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let rows = bind_mysql(sqlx::query(&built.sql), &built.params)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            rows.iter()
                .map(|r| decode_mysql_row(r, &self.planner))
                .collect()
        }

        async fn find_page(&self, request: PageRequest) -> Result<Page<R>, RepositoryError> {
            let total = self.count().await?;
            let built = self
                .planner
                .plan_find_page(request.offset(), request.limit())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let rows = bind_mysql(sqlx::query(&built.sql), &built.params)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let items = rows
                .iter()
                .map(|r| decode_mysql_row(r, &self.planner))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Page {
                items,
                total,
                offset: request.offset(),
                limit: request.limit(),
            })
        }

        async fn count(&self) -> Result<usize, RepositoryError> {
            let sql = self
                .planner
                .plan_count()
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let count: i64 = sqlx::query_scalar(&sql)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            usize::try_from(count).map_err(|e| RepositoryError::Storage(e.to_string()))
        }

        async fn save(&self, entity: R) -> Result<R, RepositoryError> {
            let built = self
                .planner
                .plan_upsert(&entity)
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            bind_mysql(sqlx::query(&built.sql), &built.params)
                .execute(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(entity)
        }

        async fn delete_by_id(&self, id: &Id) -> Result<bool, RepositoryError> {
            let built = self
                .planner
                .plan_delete_by_id(id.clone().into())
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            let res = bind_mysql(sqlx::query(&built.sql), &built.params)
                .execute(&self.pool)
                .await
                .map_err(|e| RepositoryError::Storage(e.to_string()))?;
            Ok(res.rows_affected() > 0)
        }
    }
}

#[cfg(any(feature = "mysql", feature = "mariadb"))]
pub use mysql_impl::MySqlRelationalRepository;
