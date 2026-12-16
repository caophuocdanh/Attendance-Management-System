use crate::DbPool;
use anyhow::{anyhow, Result};
use shared_types::{
    CreateDepartmentRequest, CreateEmployeeRequest, DepartmentDto, EmployeeBiometricsDto,
    EmployeeDetailDto, EmployeeDto, EmployeeHistoryDto, EmployeeQuery, RawAttendanceQuery,
    RawAttendanceRowDto, UpdateDepartmentRequest, UpdateEmployeeRequest,
};
use sqlx::Row;
use uuid::Uuid;

impl DbPool {
    // --- Departments (Phẳng) ---

    pub async fn list_departments(&self) -> Result<Vec<DepartmentDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let rows = sqlx::query(
                    "SELECT d.id, d.code, d.name, d.description, d.created_at,
                            (SELECT COUNT(*) FROM employees e WHERE e.department_id = d.id AND e.deleted_at IS NULL) AS employee_count
                     FROM departments d
                     ORDER BY d.name ASC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| DepartmentDto {
                        id: r.get("id"),
                        code: r.get("code"),
                        name: r.get("name"),
                        description: r.get("description"),
                        employee_count: r.get("employee_count"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
            DbPool::Postgres(p) => {
                let rows = sqlx::query(
                    "SELECT d.id, d.code, d.name, d.description, d.created_at::TEXT AS created_at,
                            (SELECT COUNT(*) FROM employees e WHERE e.department_id = d.id AND e.deleted_at IS NULL) AS employee_count
                     FROM departments d
                     ORDER BY d.name ASC",
                )
                .fetch_all(p)
                .await?;
                Ok(rows
                    .into_iter()
                    .map(|r| DepartmentDto {
                        id: r.get("id"),
                        code: r.get("code"),
                        name: r.get("name"),
                        description: r.get("description"),
                        employee_count: r.get("employee_count"),
                        created_at: r.get("created_at"),
                    })
                    .collect())
            }
        }
    }

    pub async fn get_department(&self, id: &str) -> Result<Option<DepartmentDto>> {
        let all = self.list_departments().await?;
        Ok(all.into_iter().find(|d| d.id == id))
    }

    pub async fn create_department(&self, req: &CreateDepartmentRequest) -> Result<DepartmentDto> {
        let id = Uuid::new_v4().to_string();
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO departments (id, code, name, description) VALUES (?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(req.code.trim())
                .bind(req.name.trim())
                .bind(req.description.as_deref().map(str::trim))
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO departments (id, code, name, description) VALUES ($1, $2, $3, $4)",
                )
                .bind(&id)
                .bind(req.code.trim())
                .bind(req.name.trim())
                .bind(req.description.as_deref().map(str::trim))
                .execute(p)
                .await?;
            }
        }
        self.get_department(&id)
            .await?
            .ok_or_else(|| anyhow!("Không thể đọc lại phòng ban vừa tạo"))
    }

    pub async fn update_department(
        &self,
        id: &str,
        req: &UpdateDepartmentRequest,
    ) -> Result<Option<DepartmentDto>> {
        let Some(cur) = self.get_department(id).await? else {
            return Ok(None);
        };
        let code = req.code.as_deref().map(str::trim).unwrap_or(&cur.code);
        let name = req.name.as_deref().map(str::trim).unwrap_or(&cur.name);
        let desc = req.description.as_ref().or(cur.description.as_ref());

        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "UPDATE departments SET code = ?, name = ?, description = ?, updated_at = datetime('now') WHERE id = ?",
                )
                .bind(code)
                .bind(name)
                .bind(desc)
                .bind(id)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "UPDATE departments SET code = $1, name = $2, description = $3, updated_at = NOW() WHERE id = $4",
                )
                .bind(code)
                .bind(name)
                .bind(desc)
                .bind(id)
                .execute(p)
                .await?;
            }
        }
        self.get_department(id).await
    }

    pub async fn delete_department(&self, id: &str) -> Result<bool> {
        let affected = match self {
            DbPool::Sqlite(p) => {
                sqlx::query("DELETE FROM departments WHERE id = ?")
                    .bind(id)
                    .execute(p)
                    .await?
                    .rows_affected()
            }
            DbPool::Postgres(p) => {
                sqlx::query("DELETE FROM departments WHERE id = $1")
                    .bind(id)
                    .execute(p)
                    .await?
                    .rows_affected()
            }
        };
        Ok(affected > 0)
    }

    // --- Employees ---

    pub async fn list_employees(
        &self,
        q: &EmployeeQuery,
        deleted: bool,
        forced_department_id: Option<&str>,
    ) -> Result<(Vec<EmployeeDto>, u64)> {
        let page = q.page.unwrap_or(1).max(1);
        let limit = q.limit.unwrap_or(50).clamp(1, 500);
        let offset = (page - 1) * limit;

        let search_like = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.to_lowercase()));
        let dept_filter = forced_department_id
            .map(|s| s.to_string())
            .or_else(|| q.department_id.clone().filter(|s| !s.is_empty()));
        let status_filter = q.status.clone().filter(|s| !s.is_empty());
        let priv_filter = q.privilege.clone().filter(|s| matches!(s.as_str(), "admin" | "user"));
        let shift_filter = q.default_shift_id.clone().filter(|s| !s.is_empty());

        match self {
            DbPool::Sqlite(p) => {
                let mut conds = vec![if deleted {
                    "e.deleted_at IS NOT NULL".to_string()
                } else {
                    "e.deleted_at IS NULL".to_string()
                }];
                if search_like.is_some() {
                    conds.push("(LOWER(e.full_name) LIKE ? OR LOWER(COALESCE(e.mcc_name, '')) LIKE ? OR LOWER(e.employee_code) LIKE ? OR CAST(e.enroll_id AS TEXT) LIKE ?)".to_string());
                }
                if dept_filter.is_some() {
                    conds.push("e.department_id = ?".to_string());
                }
                if status_filter.is_some() {
                    conds.push("e.status = ?".to_string());
                }
                if priv_filter.is_some() {
                    conds.push("COALESCE(eb.privilege, 'user') = ?".to_string());
                }
                if let Some(ref sf) = shift_filter {
                    if sf == "__none__" {
                        conds.push("(e.default_shift_id IS NULL OR e.default_shift_id = '')".to_string());
                    } else {
                        conds.push("e.default_shift_id = ?".to_string());
                    }
                }
                if let Some(has_bio) = q.has_biometric {
                    if has_bio {
                        conds.push("(COALESCE(eb.fingerprint_count, 0) > 0 OR eb.card_number IS NOT NULL OR eb.face_template IS NOT NULL)".to_string());
                    } else {
                        conds.push("(COALESCE(eb.fingerprint_count, 0) = 0 AND eb.card_number IS NULL AND eb.face_template IS NULL)".to_string());
                    }
                }
                let where_sql = conds.join(" AND ");

                let count_sql = format!(
                    "SELECT COUNT(*) FROM employees e LEFT JOIN employee_biometrics eb ON eb.employee_id = e.id WHERE {}",
                    where_sql
                );
                let mut cq = sqlx::query_scalar::<_, i64>(&count_sql);
                if let Some(ref s) = search_like {
                    cq = cq.bind(s).bind(s).bind(s).bind(s);
                }
                if let Some(ref d) = dept_filter {
                    cq = cq.bind(d);
                }
                if let Some(ref st) = status_filter {
                    cq = cq.bind(st);
                }
                if let Some(ref pr) = priv_filter {
                    cq = cq.bind(pr);
                }
                if let Some(ref sf) = shift_filter {
                    if sf != "__none__" {
                        cq = cq.bind(sf);
                    }
                }
                let total = cq.fetch_one(p).await? as u64;

                let list_sql = format!(
                    "SELECT e.id, e.employee_code, e.enroll_id, e.full_name, e.mcc_name, e.mcc_password, e.department_id,
                            d.name AS department_name, e.position, e.default_shift_id,
                            e.phone, e.email, e.status, e.joined_at, e.annual_leave_balance,
                            eb.card_number, COALESCE(eb.fingerprint_count, 0) AS fingerprint_count,
                            CASE WHEN eb.face_template IS NOT NULL THEN 1 ELSE 0 END AS has_face,
                            COALESCE(eb.privilege, 'user') AS privilege,
                            e.deleted_at, e.mcc_deleted_at, e.created_at
                     FROM employees e
                     LEFT JOIN departments d ON d.id = e.department_id
                     LEFT JOIN employee_biometrics eb ON eb.employee_id = e.id
                     WHERE {}
                     ORDER BY e.enroll_id ASC
                     LIMIT ? OFFSET ?",
                    where_sql
                );
                let mut lq = sqlx::query(&list_sql);
                if let Some(ref s) = search_like {
                    lq = lq.bind(s).bind(s).bind(s).bind(s);
                }
                if let Some(ref d) = dept_filter {
                    lq = lq.bind(d);
                }
                if let Some(ref st) = status_filter {
                    lq = lq.bind(st);
                }
                if let Some(ref pr) = priv_filter {
                    lq = lq.bind(pr);
                }
                if let Some(ref sf) = shift_filter {
                    if sf != "__none__" {
                        lq = lq.bind(sf);
                    }
                }
                lq = lq.bind(limit as i64).bind(offset as i64);

                let rows = lq.fetch_all(p).await?;
                Ok((rows.iter().map(map_sqlite_employee).collect(), total))
            }
            DbPool::Postgres(p) => {
                let deleted_flag = deleted;
                let has_bio_filter: Option<bool> = q.has_biometric;
                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*)
                     FROM employees e
                     LEFT JOIN employee_biometrics eb ON eb.employee_id = e.id
                     WHERE ($1::BOOLEAN = FALSE AND e.deleted_at IS NULL OR $1::BOOLEAN = TRUE AND e.deleted_at IS NOT NULL)
                       AND ($2::TEXT IS NULL OR LOWER(e.full_name) LIKE $2 OR LOWER(COALESCE(e.mcc_name, '')) LIKE $2 OR LOWER(e.employee_code) LIKE $2 OR e.enroll_id::TEXT LIKE $2)
                       AND ($3::TEXT IS NULL OR e.department_id = $3)
                       AND ($4::TEXT IS NULL OR e.status = $4)
                       AND ($5::BOOLEAN IS NULL
                            OR ($5 = TRUE AND (COALESCE(eb.fingerprint_count, 0) > 0 OR eb.card_number IS NOT NULL OR eb.face_template IS NOT NULL))
                            OR ($5 = FALSE AND COALESCE(eb.fingerprint_count, 0) = 0 AND eb.card_number IS NULL AND eb.face_template IS NULL))
                       AND ($6::TEXT IS NULL OR COALESCE(eb.privilege, 'user') = $6)
                       AND ($7::TEXT IS NULL
                            OR ($7 = '__none__' AND (e.default_shift_id IS NULL OR e.default_shift_id = ''))
                            OR ($7 <> '__none__' AND e.default_shift_id = $7))",
                )
                .bind(deleted_flag)
                .bind(&search_like)
                .bind(&dept_filter)
                .bind(&status_filter)
                .bind(has_bio_filter)
                .bind(&priv_filter)
                .bind(&shift_filter)
                .fetch_one(p)
                .await?;

                let rows = sqlx::query(
                    "SELECT e.id, e.employee_code, e.enroll_id::BIGINT AS enroll_id, e.full_name, e.mcc_name, e.mcc_password, e.department_id,
                            d.name AS department_name, e.position, e.default_shift_id,
                            e.phone, e.email, e.status, e.joined_at::TEXT AS joined_at, e.annual_leave_balance,
                            eb.card_number, COALESCE(eb.fingerprint_count, 0)::BIGINT AS fingerprint_count,
                            (eb.face_template IS NOT NULL) AS has_face,
                            COALESCE(eb.privilege, 'user') AS privilege,
                            e.deleted_at::TEXT AS deleted_at, e.mcc_deleted_at::TEXT AS mcc_deleted_at,
                            e.created_at::TEXT AS created_at
                     FROM employees e
                     LEFT JOIN departments d ON d.id = e.department_id
                     LEFT JOIN employee_biometrics eb ON eb.employee_id = e.id
                     WHERE ($1::BOOLEAN = FALSE AND e.deleted_at IS NULL OR $1::BOOLEAN = TRUE AND e.deleted_at IS NOT NULL)
                       AND ($2::TEXT IS NULL OR LOWER(e.full_name) LIKE $2 OR LOWER(COALESCE(e.mcc_name, '')) LIKE $2 OR LOWER(e.employee_code) LIKE $2 OR e.enroll_id::TEXT LIKE $2)
                       AND ($3::TEXT IS NULL OR e.department_id = $3)
                       AND ($4::TEXT IS NULL OR e.status = $4)
                       AND ($5::BOOLEAN IS NULL
                            OR ($5 = TRUE AND (COALESCE(eb.fingerprint_count, 0) > 0 OR eb.card_number IS NOT NULL OR eb.face_template IS NOT NULL))
                            OR ($5 = FALSE AND COALESCE(eb.fingerprint_count, 0) = 0 AND eb.card_number IS NULL AND eb.face_template IS NULL))
                       AND ($6::TEXT IS NULL OR COALESCE(eb.privilege, 'user') = $6)
                       AND ($7::TEXT IS NULL
                            OR ($7 = '__none__' AND (e.default_shift_id IS NULL OR e.default_shift_id = ''))
                            OR ($7 <> '__none__' AND e.default_shift_id = $7))
                     ORDER BY e.enroll_id ASC
                     LIMIT $8 OFFSET $9",
                )
                .bind(deleted_flag)
                .bind(&search_like)
                .bind(&dept_filter)
                .bind(&status_filter)
                .bind(has_bio_filter)
                .bind(&priv_filter)
                .bind(&shift_filter)
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(p)
                .await?;

                Ok((rows.iter().map(map_pg_employee).collect(), total as u64))
            }
        }
    }

    pub async fn get_employee(&self, id: &str) -> Result<Option<EmployeeDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let row = sqlx::query(
                    "SELECT e.id, e.employee_code, e.enroll_id, e.full_name, e.mcc_name, e.mcc_password, e.department_id,
                            d.name AS department_name, e.position, e.default_shift_id,
                            e.phone, e.email, e.status, e.joined_at, e.annual_leave_balance,
                            eb.card_number, COALESCE(eb.fingerprint_count, 0) AS fingerprint_count,
                            CASE WHEN eb.face_template IS NOT NULL THEN 1 ELSE 0 END AS has_face,
                            COALESCE(eb.privilege, 'user') AS privilege,
                            e.deleted_at, e.mcc_deleted_at, e.created_at
                     FROM employees e
                     LEFT JOIN departments d ON d.id = e.department_id
                     LEFT JOIN employee_biometrics eb ON eb.employee_id = e.id
                     WHERE e.id = ?",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_sqlite_employee))
            }
            DbPool::Postgres(p) => {
                let row = sqlx::query(
                    "SELECT e.id, e.employee_code, e.enroll_id::BIGINT AS enroll_id, e.full_name, e.mcc_name, e.mcc_password, e.department_id,
                            d.name AS department_name, e.position, e.default_shift_id,
                            e.phone, e.email, e.status, e.joined_at::TEXT AS joined_at, e.annual_leave_balance,
                            eb.card_number, COALESCE(eb.fingerprint_count, 0)::BIGINT AS fingerprint_count,
                            (eb.face_template IS NOT NULL) AS has_face,
                            COALESCE(eb.privilege, 'user') AS privilege,
                            e.deleted_at::TEXT AS deleted_at, e.mcc_deleted_at::TEXT AS mcc_deleted_at,
                            e.created_at::TEXT AS created_at
                     FROM employees e
                     LEFT JOIN departments d ON d.id = e.department_id
                     LEFT JOIN employee_biometrics eb ON eb.employee_id = e.id
                     WHERE e.id = $1",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                Ok(row.as_ref().map(map_pg_employee))
            }
        }
    }

    pub async fn get_employee_by_enroll_id(&self, enroll_id: i64) -> Result<Option<EmployeeDto>> {
        match self {
            DbPool::Sqlite(p) => {
                let id: Option<String> =
                    sqlx::query_scalar("SELECT id FROM employees WHERE enroll_id = ?")
                        .bind(enroll_id)
                        .fetch_optional(p)
                        .await?;
                if let Some(eid) = id {
                    self.get_employee(&eid).await
                } else {
                    Ok(None)
                }
            }
            DbPool::Postgres(p) => {
                let id: Option<String> =
                    sqlx::query_scalar("SELECT id FROM employees WHERE enroll_id = $1")
                        .bind(enroll_id as i32)
                        .fetch_optional(p)
                        .await?;
                if let Some(eid) = id {
                    self.get_employee(&eid).await
                } else {
                    Ok(None)
                }
            }
        }
    }

    pub async fn get_employee_detail(&self, id: &str) -> Result<Option<EmployeeDetailDto>> {
        let Some(emp) = self.get_employee(id).await? else {
            return Ok(None);
        };
        let (biometrics, history) = match self {
            DbPool::Sqlite(p) => {
                let bio_row = sqlx::query(
                    "SELECT card_number, fingerprint_count, face_template, privilege, updated_at FROM employee_biometrics WHERE employee_id = ?",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                let bio = bio_row
                    .map(|r| EmployeeBiometricsDto {
                        card_number: r.get("card_number"),
                        fingerprint_count: r.get("fingerprint_count"),
                        has_face: r.get::<Option<Vec<u8>>, _>("face_template").is_some(),
                        privilege: r.get("privilege"),
                        updated_at: r.get("updated_at"),
                    })
                    .unwrap_or(EmployeeBiometricsDto {
                        card_number: emp.card_number.clone(),
                        fingerprint_count: emp.fingerprint_count,
                        has_face: emp.has_face,
                        privilege: "user".to_string(),
                        updated_at: None,
                    });

                let hrows = sqlx::query(
                    "SELECT id, change_type, old_value, new_value, effective_date, created_at FROM employee_history WHERE employee_id = ? ORDER BY created_at DESC LIMIT 50",
                )
                .bind(id)
                .fetch_all(p)
                .await?;
                let history = hrows
                    .into_iter()
                    .map(|r| EmployeeHistoryDto {
                        id: r.get("id"),
                        change_type: r.get("change_type"),
                        old_value: r.get("old_value"),
                        new_value: r.get("new_value"),
                        effective_date: r.get("effective_date"),
                        created_at: r.get("created_at"),
                    })
                    .collect();
                (bio, history)
            }
            DbPool::Postgres(p) => {
                let bio_row = sqlx::query(
                    "SELECT card_number, fingerprint_count::BIGINT AS fingerprint_count, face_template, privilege, updated_at::TEXT AS updated_at FROM employee_biometrics WHERE employee_id = $1",
                )
                .bind(id)
                .fetch_optional(p)
                .await?;
                let bio = bio_row
                    .map(|r| EmployeeBiometricsDto {
                        card_number: r.get("card_number"),
                        fingerprint_count: r.get("fingerprint_count"),
                        has_face: r.get::<Option<Vec<u8>>, _>("face_template").is_some(),
                        privilege: r.get("privilege"),
                        updated_at: r.get("updated_at"),
                    })
                    .unwrap_or(EmployeeBiometricsDto {
                        card_number: emp.card_number.clone(),
                        fingerprint_count: emp.fingerprint_count,
                        has_face: emp.has_face,
                        privilege: "user".to_string(),
                        updated_at: None,
                    });

                let hrows = sqlx::query(
                    "SELECT id, change_type, old_value, new_value, effective_date::TEXT AS effective_date, created_at::TEXT AS created_at FROM employee_history WHERE employee_id = $1 ORDER BY created_at DESC LIMIT 50",
                )
                .bind(id)
                .fetch_all(p)
                .await?;
                let history = hrows
                    .into_iter()
                    .map(|r| EmployeeHistoryDto {
                        id: r.get("id"),
                        change_type: r.get("change_type"),
                        old_value: r.get("old_value"),
                        new_value: r.get("new_value"),
                        effective_date: r.get("effective_date"),
                        created_at: r.get("created_at"),
                    })
                    .collect();
                (bio, history)
            }
        };

        Ok(Some(EmployeeDetailDto {
            employee: emp,
            biometrics,
            history,
        }))
    }

    pub async fn create_employee(
        &self,
        req: &CreateEmployeeRequest,
        created_by: Option<&str>,
    ) -> Result<EmployeeDto> {
        let id = Uuid::new_v4().to_string();
        let status = req.status.as_deref().unwrap_or("active");
        let dept = req.department_id.as_deref().filter(|s| !s.is_empty());
        let resolved_shift = match req.default_shift_id.as_deref().filter(|s| !s.is_empty()) {
            Some(s) => Some(s.to_string()),
            None => self.get_default_shift_id().await,
        };
        let shift = resolved_shift.as_deref();
        let mcc_name = req.mcc_name.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let mcc_password = req.mcc_password.as_deref().map(str::trim).filter(|s| !s.is_empty());

        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO employees (id, employee_code, enroll_id, full_name, mcc_name, mcc_password, department_id, default_shift_id, position, phone, email, status, joined_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(req.employee_code.trim())
                .bind(req.enroll_id)
                .bind(req.full_name.trim())
                .bind(mcc_name)
                .bind(mcc_password)
                .bind(dept)
                .bind(shift)
                .bind(req.position.as_deref().map(str::trim))
                .bind(req.phone.as_deref().map(str::trim))
                .bind(req.email.as_deref().map(str::trim))
                .bind(status)
                .bind(req.joined_at.as_deref().filter(|s| !s.is_empty()))
                .execute(p)
                .await?;

                let bio_id = Uuid::new_v4().to_string();
                sqlx::query(
                    "INSERT INTO employee_biometrics (id, employee_id, card_number, fingerprint_count) VALUES (?, ?, ?, 0)",
                )
                .bind(&bio_id)
                .bind(&id)
                .bind(req.card_number.as_deref().filter(|s| !s.is_empty()))
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                let joined_date = req
                    .joined_at
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                sqlx::query(
                    "INSERT INTO employees (id, employee_code, enroll_id, full_name, mcc_name, mcc_password, department_id, default_shift_id, position, phone, email, status, joined_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
                )
                .bind(&id)
                .bind(req.employee_code.trim())
                .bind(req.enroll_id as i32)
                .bind(req.full_name.trim())
                .bind(mcc_name)
                .bind(mcc_password)
                .bind(dept)
                .bind(shift)
                .bind(req.position.as_deref().map(str::trim))
                .bind(req.phone.as_deref().map(str::trim))
                .bind(req.email.as_deref().map(str::trim))
                .bind(status)
                .bind(joined_date)
                .execute(p)
                .await?;

                let bio_id = Uuid::new_v4().to_string();
                sqlx::query(
                    "INSERT INTO employee_biometrics (id, employee_id, card_number, fingerprint_count) VALUES ($1, $2, $3, 0)",
                )
                .bind(&bio_id)
                .bind(&id)
                .bind(req.card_number.as_deref().filter(|s| !s.is_empty()))
                .execute(p)
                .await?;
            }
        }

        let _ = self
            .insert_employee_history(&id, "created", None, Some(req.full_name.trim()), created_by)
            .await;

        self.get_employee(&id)
            .await?
            .ok_or_else(|| anyhow!("Không thể đọc lại nhân viên vừa tạo"))
    }

    pub async fn update_employee(
        &self,
        id: &str,
        req: &UpdateEmployeeRequest,
        changed_by: Option<&str>,
    ) -> Result<Option<EmployeeDto>> {
        let Some(cur) = self.get_employee(id).await? else {
            return Ok(None);
        };

        let code = req.employee_code.as_deref().map(str::trim).unwrap_or(&cur.employee_code);
        let enroll_id = req.enroll_id.unwrap_or(cur.enroll_id);
        let full_name = req.full_name.as_deref().map(str::trim).unwrap_or(&cur.full_name);
        let mcc_name = match &req.mcc_name {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim()),
            None => cur.mcc_name.as_deref(),
        };
        let mcc_password = match &req.mcc_password {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim()),
            None => cur.mcc_password.as_deref(),
        };
        let dept_id = match &req.department_id {
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.as_str()),
            None => cur.department_id.as_deref(),
        };
        let shift_id = match &req.default_shift_id {
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.as_str()),
            None => cur.default_shift_id.as_deref(),
        };
        let pos = match &req.position {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim()),
            None => cur.position.as_deref(),
        };
        let phone = match &req.phone {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim()),
            None => cur.phone.as_deref(),
        };
        let email = match &req.email {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim()),
            None => cur.email.as_deref(),
        };
        let joined_at = match &req.joined_at {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim()),
            None => cur.joined_at.as_deref(),
        };
        let status = req.status.as_deref().unwrap_or(&cur.status);
        let leave_bal = req.annual_leave_balance.unwrap_or(cur.annual_leave_balance);

        let bio_touch = req.card_number.is_some()
            || req.fingerprint_count.is_some()
            || req.has_face.is_some()
            || req.privilege.is_some();

        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "UPDATE employees SET employee_code=?, enroll_id=?, full_name=?, mcc_name=?, mcc_password=?, department_id=?, default_shift_id=?, position=?, phone=?, email=?, status=?, joined_at=?, annual_leave_balance=?, updated_at=datetime('now') WHERE id=?",
                )
                .bind(code)
                .bind(enroll_id)
                .bind(full_name)
                .bind(mcc_name)
                .bind(mcc_password)
                .bind(dept_id)
                .bind(shift_id)
                .bind(pos)
                .bind(phone)
                .bind(email)
                .bind(status)
                .bind(joined_at)
                .bind(leave_bal)
                .bind(id)
                .execute(p)
                .await?;

                if bio_touch {
                    let cur_detail = self.get_employee_detail(id).await?;
                    let cur_bio = cur_detail.as_ref().map(|d| &d.biometrics);
                    let card_val = match &req.card_number {
                        Some(s) if s.trim().is_empty() => None,
                        Some(s) => Some(s.trim().to_string()),
                        None => cur_bio.and_then(|b| b.card_number.clone()),
                    };
                    let fp_val = req
                        .fingerprint_count
                        .unwrap_or_else(|| cur_bio.map(|b| b.fingerprint_count).unwrap_or(0))
                        .max(0);
                    let priv_val = req
                        .privilege
                        .as_deref()
                        .filter(|s| matches!(*s, "user" | "admin"))
                        .unwrap_or_else(|| cur_bio.map(|b| b.privilege.as_str()).unwrap_or("user"))
                        .to_string();
                    let face_flag: Option<i64> = req.has_face.map(|b| if b { 1 } else { 0 });

                    sqlx::query(
                        "INSERT INTO employee_biometrics (id, employee_id, card_number, fingerprint_count, face_template, privilege)
                         VALUES (?, ?, ?, ?, CASE WHEN ? = 1 THEN 'ENABLED' ELSE NULL END, ?)
                         ON CONFLICT(employee_id) DO UPDATE SET
                            card_number = excluded.card_number,
                            fingerprint_count = excluded.fingerprint_count,
                            face_template = CASE
                                WHEN ? IS NULL THEN employee_biometrics.face_template
                                WHEN ? = 1 THEN COALESCE(employee_biometrics.face_template, 'ENABLED')
                                ELSE NULL
                            END,
                            privilege = excluded.privilege,
                            updated_at = datetime('now')",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(id)
                    .bind(card_val)
                    .bind(fp_val)
                    .bind(face_flag.unwrap_or(0))
                    .bind(priv_val)
                    .bind(face_flag)
                    .bind(face_flag)
                    .execute(p)
                    .await?;
                }
            }
            DbPool::Postgres(p) => {
                let joined_date = joined_at
                    .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                sqlx::query(
                    "UPDATE employees SET employee_code=$1, enroll_id=$2, full_name=$3, mcc_name=$4, mcc_password=$5, department_id=$6, default_shift_id=$7, position=$8, phone=$9, email=$10, status=$11, joined_at=$12, annual_leave_balance=$13, updated_at=NOW() WHERE id=$14",
                )
                .bind(code)
                .bind(enroll_id as i32)
                .bind(full_name)
                .bind(mcc_name)
                .bind(mcc_password)
                .bind(dept_id)
                .bind(shift_id)
                .bind(pos)
                .bind(phone)
                .bind(email)
                .bind(status)
                .bind(joined_date)
                .bind(leave_bal)
                .bind(id)
                .execute(p)
                .await?;

                if bio_touch {
                    let cur_detail = self.get_employee_detail(id).await?;
                    let cur_bio = cur_detail.as_ref().map(|d| &d.biometrics);
                    let card_val = match &req.card_number {
                        Some(s) if s.trim().is_empty() => None,
                        Some(s) => Some(s.trim().to_string()),
                        None => cur_bio.and_then(|b| b.card_number.clone()),
                    };
                    let fp_val = req
                        .fingerprint_count
                        .unwrap_or_else(|| cur_bio.map(|b| b.fingerprint_count).unwrap_or(0))
                        .max(0) as i32;
                    let priv_val = req
                        .privilege
                        .as_deref()
                        .filter(|s| matches!(*s, "user" | "admin"))
                        .unwrap_or_else(|| cur_bio.map(|b| b.privilege.as_str()).unwrap_or("user"))
                        .to_string();

                    sqlx::query(
                        "INSERT INTO employee_biometrics (id, employee_id, card_number, fingerprint_count, face_template, privilege)
                         VALUES ($1, $2, $3, $4, CASE WHEN $5::BOOLEAN IS TRUE THEN 'ENABLED' ELSE NULL END, $6)
                         ON CONFLICT(employee_id) DO UPDATE SET
                            card_number = excluded.card_number,
                            fingerprint_count = excluded.fingerprint_count,
                            face_template = CASE
                                WHEN $5::BOOLEAN IS NULL THEN employee_biometrics.face_template
                                WHEN $5::BOOLEAN IS TRUE THEN COALESCE(employee_biometrics.face_template, 'ENABLED')
                                ELSE NULL
                            END,
                            privilege = excluded.privilege,
                            updated_at = NOW()",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(id)
                    .bind(card_val)
                    .bind(fp_val)
                    .bind(req.has_face)
                    .bind(priv_val)
                    .execute(p)
                    .await?;
                }
            }
        }

        if cur.department_id.as_deref() != dept_id {
            let _ = self
                .insert_employee_history(
                    id,
                    "department_transfer",
                    cur.department_name.as_deref(),
                    dept_id,
                    changed_by,
                )
                .await;
        }
        if cur.status != status {
            let _ = self
                .insert_employee_history(id, "status_change", Some(&cur.status), Some(status), changed_by)
                .await;
        }

        self.get_employee(id).await
    }

    pub async fn upsert_employee_biometrics_from_device(
        &self,
        enroll_id: i64,
        full_name: &str,
        password: Option<&str>,
        card_number: Option<&str>,
        fingerprint_count: i64,
        privilege: &str,
        overwrite: bool,
    ) -> Result<&'static str> {
        if let Some(existing) = self.get_employee_by_enroll_id(enroll_id).await? {
            let incoming_pw = password.map(str::trim).filter(|s| !s.is_empty());
            let incoming_card = card_number.map(str::trim).filter(|s| !s.is_empty());
            if !overwrite {
                let need_fp = fingerprint_count > existing.fingerprint_count;
                let need_card = existing.card_number.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_none()
                    && incoming_card.is_some();
                let need_pw = existing.mcc_password.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_none()
                    && incoming_pw.is_some();

                if !need_fp && !need_card && !need_pw {
                    return Ok("skipped");
                }

                self.update_employee(
                    &existing.id,
                    &UpdateEmployeeRequest {
                        employee_code: None,
                        enroll_id: None,
                        full_name: None,
                        mcc_name: None,
                        mcc_password: if need_pw { incoming_pw.map(str::to_string) } else { None },
                        department_id: None,
                        default_shift_id: None,
                        position: None,
                        phone: None,
                        email: None,
                        status: None,
                        joined_at: None,
                        annual_leave_balance: None,
                        card_number: if need_card { incoming_card.map(str::to_string) } else { None },
                        fingerprint_count: if need_fp { Some(fingerprint_count) } else { None },
                        has_face: None,
                        privilege: None,
                    },
                    None,
                )
                .await?;
                return Ok("updated");
            }
            let mcc_name_to_set = if full_name.trim().is_empty() {
                existing.mcc_name.clone()
            } else {
                Some(full_name.trim().to_string())
            };
            let mcc_password_to_set = password
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| existing.mcc_password.clone());
            self.update_employee(
                &existing.id,
                &UpdateEmployeeRequest {
                    employee_code: None,
                    enroll_id: None,
                    full_name: None,
                    mcc_name: mcc_name_to_set,
                    mcc_password: mcc_password_to_set,
                    department_id: None,
                    default_shift_id: None,
                    position: None,
                    phone: None,
                    email: None,
                    status: None,
                    joined_at: None,
                    annual_leave_balance: None,
                    card_number: card_number.map(|s| s.to_string()),
                    fingerprint_count: Some(fingerprint_count),
                    has_face: None,
                    privilege: Some(privilege.to_string()),
                },
                None,
            )
            .await?;
            return Ok("updated");
        }

        let code = format!("NV{:04}", enroll_id);
        let name = if full_name.trim().is_empty() {
            format!("Nhân viên #{}", enroll_id)
        } else {
            full_name.trim().to_string()
        };
        let created = self
            .create_employee(
                &CreateEmployeeRequest {
                    employee_code: code,
                    enroll_id,
                    full_name: name.clone(),
                    mcc_name: Some(name),
                    mcc_password: password.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
                    department_id: None,
                    default_shift_id: None,
                    position: None,
                    phone: None,
                    email: None,
                    status: Some("active".to_string()),
                    joined_at: None,
                    card_number: card_number.map(|s| s.to_string()),
                },
                None,
            )
            .await?;
        self.set_biometrics_counts(&created.id, card_number, fingerprint_count, privilege)
            .await?;
        Ok("added")
    }

    async fn set_biometrics_counts(
        &self,
        employee_id: &str,
        card_number: Option<&str>,
        fingerprint_count: i64,
        privilege: &str,
    ) -> Result<()> {
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO employee_biometrics (id, employee_id, card_number, fingerprint_count, privilege) VALUES (?, ?, ?, ?, ?)
                     ON CONFLICT(employee_id) DO UPDATE SET card_number = COALESCE(excluded.card_number, employee_biometrics.card_number), fingerprint_count = excluded.fingerprint_count, privilege = excluded.privilege, updated_at = datetime('now')",
                )
                .bind(Uuid::new_v4().to_string())
                .bind(employee_id)
                .bind(card_number)
                .bind(fingerprint_count)
                .bind(privilege)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                sqlx::query(
                    "INSERT INTO employee_biometrics (id, employee_id, card_number, fingerprint_count, privilege) VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT(employee_id) DO UPDATE SET card_number = COALESCE(excluded.card_number, employee_biometrics.card_number), fingerprint_count = excluded.fingerprint_count, privilege = excluded.privilege, updated_at = NOW()",
                )
                .bind(Uuid::new_v4().to_string())
                .bind(employee_id)
                .bind(card_number)
                .bind(fingerprint_count as i32)
                .bind(privilege)
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn soft_delete_employees(&self, ids: &[String]) -> Result<u64> {
        let mut count = 0u64;
        for id in ids {
            let aff = match self {
                DbPool::Sqlite(p) => {
                    sqlx::query("UPDATE employees SET deleted_at = datetime('now'), updated_at = datetime('now') WHERE id = ? AND deleted_at IS NULL")
                        .bind(id)
                        .execute(p)
                        .await?
                        .rows_affected()
                }
                DbPool::Postgres(p) => {
                    sqlx::query("UPDATE employees SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL")
                        .bind(id)
                        .execute(p)
                        .await?
                        .rows_affected()
                }
            };
            count += aff;
        }
        Ok(count)
    }

    pub async fn restore_employees(&self, ids: &[String]) -> Result<u64> {
        let mut count = 0u64;
        for id in ids {
            let aff = match self {
                DbPool::Sqlite(p) => {
                    sqlx::query("UPDATE employees SET deleted_at = NULL, updated_at = datetime('now') WHERE id = ? AND deleted_at IS NOT NULL")
                        .bind(id)
                        .execute(p)
                        .await?
                        .rows_affected()
                }
                DbPool::Postgres(p) => {
                    sqlx::query("UPDATE employees SET deleted_at = NULL, updated_at = NOW() WHERE id = $1 AND deleted_at IS NOT NULL")
                        .bind(id)
                        .execute(p)
                        .await?
                        .rows_affected()
                }
            };
            count += aff;
        }
        Ok(count)
    }

    pub async fn mark_employees_mcc_deleted(&self, ids: &[String]) -> Result<()> {
        for id in ids {
            match self {
                DbPool::Sqlite(p) => {
                    sqlx::query("UPDATE employees SET mcc_deleted_at = datetime('now'), updated_at = datetime('now') WHERE id = ?")
                        .bind(id)
                        .execute(p)
                        .await?;
                }
                DbPool::Postgres(p) => {
                    sqlx::query("UPDATE employees SET mcc_deleted_at = NOW(), updated_at = NOW() WHERE id = $1")
                        .bind(id)
                        .execute(p)
                        .await?;
                }
            }
        }
        Ok(())
    }

    pub async fn hard_delete_trashed_employees(&self, ids: &[String]) -> Result<u64> {
        let mut count = 0u64;
        for id in ids {
            let aff = match self {
                DbPool::Sqlite(p) => {
                    sqlx::query("DELETE FROM employees WHERE id = ? AND deleted_at IS NOT NULL")
                        .bind(id)
                        .execute(p)
                        .await?
                        .rows_affected()
                }
                DbPool::Postgres(p) => {
                    sqlx::query("DELETE FROM employees WHERE id = $1 AND deleted_at IS NOT NULL")
                        .bind(id)
                        .execute(p)
                        .await?
                        .rows_affected()
                }
            };
            count += aff;
        }
        Ok(count)
    }

    async fn insert_employee_history(
        &self,
        employee_id: &str,
        change_type: &str,
        old_value: Option<&str>,
        new_value: Option<&str>,
        changed_by: Option<&str>,
    ) -> Result<()> {
        let id = Uuid::new_v4().to_string();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        match self {
            DbPool::Sqlite(p) => {
                sqlx::query(
                    "INSERT INTO employee_history (id, employee_id, change_type, old_value, new_value, changed_by, effective_date) VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(employee_id)
                .bind(change_type)
                .bind(old_value)
                .bind(new_value)
                .bind(changed_by)
                .bind(&today)
                .execute(p)
                .await?;
            }
            DbPool::Postgres(p) => {
                let d = chrono::Local::now().date_naive();
                sqlx::query(
                    "INSERT INTO employee_history (id, employee_id, change_type, old_value, new_value, changed_by, effective_date) VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(&id)
                .bind(employee_id)
                .bind(change_type)
                .bind(old_value)
                .bind(new_value)
                .bind(changed_by)
                .bind(d)
                .execute(p)
                .await?;
            }
        }
        Ok(())
    }

    // --- Raw Attendance Logs (Joined with Employees & Devices) ---

    pub async fn query_raw_attendance(
        &self,
        q: &RawAttendanceQuery,
        forced_department_id: Option<&str>,
    ) -> Result<(Vec<RawAttendanceRowDto>, u64)> {
        let page = q.page.unwrap_or(1).max(1);
        let limit = q.limit.unwrap_or(50).clamp(1, 10000);
        let offset = (page - 1) * limit;

        let search_like = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.to_lowercase()));
        let dept_filter = forced_department_id
            .map(|s| s.to_string())
            .or_else(|| q.department_id.clone().filter(|s| !s.is_empty()));
        let dev_filter = q.device_id.clone().filter(|s| !s.is_empty());
        let mode_filter = q.verify_mode.clone().filter(|s| !s.is_empty());
        let state_filter = q.in_out_state;
        let unassigned_only = q.unassigned_only.unwrap_or(false);
        let date_from = q.date_from.clone().filter(|s| !s.is_empty());
        let date_to = q
            .date_to
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|d| format!("{}T23:59:59Z", d));

        match self {
            DbPool::Sqlite(p) => {
                let mut conds = vec!["1=1".to_string()];
                if date_from.is_some() {
                    conds.push("r.punch_time >= ?".to_string());
                }
                if date_to.is_some() {
                    conds.push("r.punch_time <= ?".to_string());
                }
                if dev_filter.is_some() {
                    conds.push("r.device_id = ?".to_string());
                }
                if dept_filter.is_some() {
                    conds.push("e.department_id = ?".to_string());
                }
                if mode_filter.is_some() {
                    conds.push("LOWER(r.verify_mode) = LOWER(?)".to_string());
                }
                if state_filter.is_some() {
                    conds.push("r.in_out_state = ?".to_string());
                }
                if unassigned_only {
                    conds.push("e.id IS NULL".to_string());
                }
                if search_like.is_some() {
                    conds.push("(LOWER(COALESCE(e.full_name, '')) LIKE ? OR LOWER(COALESCE(e.mcc_name, '')) LIKE ? OR LOWER(COALESCE(e.employee_code, '')) LIKE ? OR CAST(r.enroll_id AS TEXT) LIKE ?)".to_string());
                }
                let where_sql = conds.join(" AND ");

                let count_sql = format!(
                    "SELECT COUNT(*) FROM raw_attendance_logs r LEFT JOIN employees e ON e.enroll_id = r.enroll_id WHERE {}",
                    where_sql
                );
                let mut cq = sqlx::query_scalar::<_, i64>(&count_sql);
                if let Some(ref v) = date_from {
                    cq = cq.bind(v);
                }
                if let Some(ref v) = date_to {
                    cq = cq.bind(v);
                }
                if let Some(ref v) = dev_filter {
                    cq = cq.bind(v);
                }
                if let Some(ref v) = dept_filter {
                    cq = cq.bind(v);
                }
                if let Some(ref v) = mode_filter {
                    cq = cq.bind(v);
                }
                if let Some(v) = state_filter {
                    cq = cq.bind(v);
                }
                if let Some(ref s) = search_like {
                    cq = cq.bind(s).bind(s).bind(s).bind(s);
                }
                let total = cq.fetch_one(p).await? as u64;

                let list_sql = format!(
                    "SELECT r.id, r.device_id, d.name AS device_name, r.enroll_id,
                            e.id AS employee_id, e.employee_code, e.full_name, e.mcc_name,
                            dep.name AS department_name, r.punch_time, r.verify_mode, r.in_out_state
                     FROM raw_attendance_logs r
                     LEFT JOIN devices d ON d.id = r.device_id
                     LEFT JOIN employees e ON e.enroll_id = r.enroll_id
                     LEFT JOIN departments dep ON dep.id = e.department_id
                     WHERE {}
                     ORDER BY r.punch_time DESC, r.id DESC
                     LIMIT ? OFFSET ?",
                    where_sql
                );
                let mut lq = sqlx::query(&list_sql);
                if let Some(ref v) = date_from {
                    lq = lq.bind(v);
                }
                if let Some(ref v) = date_to {
                    lq = lq.bind(v);
                }
                if let Some(ref v) = dev_filter {
                    lq = lq.bind(v);
                }
                if let Some(ref v) = dept_filter {
                    lq = lq.bind(v);
                }
                if let Some(ref v) = mode_filter {
                    lq = lq.bind(v);
                }
                if let Some(v) = state_filter {
                    lq = lq.bind(v);
                }
                if let Some(ref s) = search_like {
                    lq = lq.bind(s).bind(s).bind(s).bind(s);
                }
                lq = lq.bind(limit as i64).bind(offset as i64);

                let rows = lq.fetch_all(p).await?;
                let items = rows
                    .into_iter()
                    .map(|r| RawAttendanceRowDto {
                        id: r.get("id"),
                        device_id: r.get("device_id"),
                        device_name: r.get("device_name"),
                        enroll_id: r.get("enroll_id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        full_name: r.get("full_name"),
                        mcc_name: r.get("mcc_name"),
                        department_name: r.get("department_name"),
                        punch_time: r.get("punch_time"),
                        verify_mode: r.get("verify_mode"),
                        in_out_state: r.get("in_out_state"),
                    })
                    .collect();

                Ok((items, total))
            }
            DbPool::Postgres(p) => {
                let df = date_from
                    .as_deref()
                    .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                let dt = q
                    .date_to
                    .as_deref()
                    .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*)
                     FROM raw_attendance_logs r
                     LEFT JOIN employees e ON e.enroll_id = r.enroll_id
                     WHERE ($1::DATE IS NULL OR r.punch_time::DATE >= $1)
                       AND ($2::DATE IS NULL OR r.punch_time::DATE <= $2)
                       AND ($3::TEXT IS NULL OR r.device_id = $3)
                       AND ($4::TEXT IS NULL OR e.department_id = $4)
                       AND ($5::TEXT IS NULL OR LOWER(COALESCE(e.full_name, '')) LIKE $5 OR LOWER(COALESCE(e.mcc_name, '')) LIKE $5 OR LOWER(COALESCE(e.employee_code, '')) LIKE $5 OR r.enroll_id::TEXT LIKE $5)
                       AND ($6::TEXT IS NULL OR LOWER(r.verify_mode) = LOWER($6))
                       AND ($7::BIGINT IS NULL OR r.in_out_state = $7)
                       AND ($8::BOOLEAN = FALSE OR e.id IS NULL)",
                )
                .bind(df)
                .bind(dt)
                .bind(&dev_filter)
                .bind(&dept_filter)
                .bind(&search_like)
                .bind(&mode_filter)
                .bind(state_filter)
                .bind(unassigned_only)
                .fetch_one(p)
                .await?;

                let rows = sqlx::query(
                    "SELECT r.id, r.device_id, d.name AS device_name, r.enroll_id::BIGINT AS enroll_id,
                            e.id AS employee_id, e.employee_code, e.full_name, e.mcc_name,
                            dep.name AS department_name, r.punch_time::TEXT AS punch_time, r.verify_mode,
                            r.in_out_state::BIGINT AS in_out_state
                     FROM raw_attendance_logs r
                     LEFT JOIN devices d ON d.id = r.device_id
                     LEFT JOIN employees e ON e.enroll_id = r.enroll_id
                     LEFT JOIN departments dep ON dep.id = e.department_id
                     WHERE ($1::DATE IS NULL OR r.punch_time::DATE >= $1)
                       AND ($2::DATE IS NULL OR r.punch_time::DATE <= $2)
                       AND ($3::TEXT IS NULL OR r.device_id = $3)
                       AND ($4::TEXT IS NULL OR e.department_id = $4)
                       AND ($5::TEXT IS NULL OR LOWER(COALESCE(e.full_name, '')) LIKE $5 OR LOWER(COALESCE(e.mcc_name, '')) LIKE $5 OR LOWER(COALESCE(e.employee_code, '')) LIKE $5 OR r.enroll_id::TEXT LIKE $5)
                       AND ($6::TEXT IS NULL OR LOWER(r.verify_mode) = LOWER($6))
                       AND ($7::BIGINT IS NULL OR r.in_out_state = $7)
                       AND ($8::BOOLEAN = FALSE OR e.id IS NULL)
                     ORDER BY r.punch_time DESC, r.id DESC
                     LIMIT $9 OFFSET $10",
                )
                .bind(df)
                .bind(dt)
                .bind(&dev_filter)
                .bind(&dept_filter)
                .bind(&search_like)
                .bind(&mode_filter)
                .bind(state_filter)
                .bind(unassigned_only)
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(p)
                .await?;

                let items = rows
                    .into_iter()
                    .map(|r| RawAttendanceRowDto {
                        id: r.get("id"),
                        device_id: r.get("device_id"),
                        device_name: r.get("device_name"),
                        enroll_id: r.get("enroll_id"),
                        employee_id: r.get("employee_id"),
                        employee_code: r.get("employee_code"),
                        full_name: r.get("full_name"),
                        mcc_name: r.get("mcc_name"),
                        department_name: r.get("department_name"),
                        punch_time: r.get("punch_time"),
                        verify_mode: r.get("verify_mode"),
                        in_out_state: r.get("in_out_state"),
                    })
                    .collect();

                Ok((items, total as u64))
            }
        }
    }

    pub async fn bulk_assign_shift(
        &self,
        shift_id: Option<&str>,
        department_id: Option<&str>,
        only_unassigned: bool,
    ) -> Result<u64> {
        let shift_val = shift_id.map(str::trim).filter(|s| !s.is_empty());
        let dept_val = department_id.map(str::trim).filter(|s| !s.is_empty());

        match self {
            DbPool::Sqlite(p) => {
                let mut conds = vec!["deleted_at IS NULL".to_string()];
                if dept_val.is_some() {
                    conds.push("department_id = ?".to_string());
                }
                if only_unassigned {
                    conds.push("(default_shift_id IS NULL OR default_shift_id = '')".to_string());
                }
                let sql = format!(
                    "UPDATE employees SET default_shift_id = ?, updated_at = datetime('now') WHERE {}",
                    conds.join(" AND ")
                );
                let mut q = sqlx::query(&sql).bind(shift_val);
                if let Some(d) = dept_val {
                    q = q.bind(d);
                }
                let res = q.execute(p).await?;
                Ok(res.rows_affected())
            }
            DbPool::Postgres(p) => {
                let res = sqlx::query(
                    "UPDATE employees
                     SET default_shift_id = $1, updated_at = NOW()
                     WHERE deleted_at IS NULL
                       AND ($2::TEXT IS NULL OR department_id = $2)
                       AND ($3::BOOLEAN = FALSE OR default_shift_id IS NULL OR default_shift_id = '')",
                )
                .bind(shift_val)
                .bind(dept_val)
                .bind(only_unassigned)
                .execute(p)
                .await?;
                Ok(res.rows_affected())
            }
        }
    }
}

fn map_sqlite_employee(r: &sqlx::sqlite::SqliteRow) -> EmployeeDto {
    EmployeeDto {
        id: r.get("id"),
        employee_code: r.get("employee_code"),
        enroll_id: r.get("enroll_id"),
        full_name: r.get("full_name"),
        mcc_name: r.get("mcc_name"),
        mcc_password: r.get("mcc_password"),
        department_id: r.get("department_id"),
        department_name: r.get("department_name"),
        position: r.get("position"),
        default_shift_id: r.get("default_shift_id"),
        phone: r.get("phone"),
        email: r.get("email"),
        status: r.get("status"),
        joined_at: r.get("joined_at"),
        annual_leave_balance: r.get("annual_leave_balance"),
        card_number: r.get("card_number"),
        fingerprint_count: r.get("fingerprint_count"),
        has_face: r.get::<i64, _>("has_face") != 0,
        privilege: r.get("privilege"),
        deleted_at: r.get("deleted_at"),
        mcc_deleted_at: r.get("mcc_deleted_at"),
        created_at: r.get("created_at"),
    }
}

fn map_pg_employee(r: &sqlx::postgres::PgRow) -> EmployeeDto {
    EmployeeDto {
        id: r.get("id"),
        employee_code: r.get("employee_code"),
        enroll_id: r.get("enroll_id"),
        full_name: r.get("full_name"),
        mcc_name: r.get("mcc_name"),
        mcc_password: r.get("mcc_password"),
        department_id: r.get("department_id"),
        department_name: r.get("department_name"),
        position: r.get("position"),
        default_shift_id: r.get("default_shift_id"),
        phone: r.get("phone"),
        email: r.get("email"),
        status: r.get("status"),
        joined_at: r.get("joined_at"),
        annual_leave_balance: r.get("annual_leave_balance"),
        card_number: r.get("card_number"),
        fingerprint_count: r.get("fingerprint_count"),
        has_face: r.get("has_face"),
        privilege: r.get("privilege"),
        deleted_at: r.get("deleted_at"),
        mcc_deleted_at: r.get("mcc_deleted_at"),
        created_at: r.get("created_at"),
    }
}
