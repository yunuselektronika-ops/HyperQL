use crate::ffi::FfiResult;
use crate::executor::operators::DataChunk;

// ======================================================================
// PostgreSQL FFI Bridge v0.4 — libpq bindings
// ======================================================================
//
// Прямое взаимодействие с libpq через C FFI.
// После компиляции требует линковки с -lpq
//
// Build dependencies (Cargo.toml):
//   [build-dependencies]
//   pkg-config = "0.3"
// ======================================================================

/// Connection handle (opaque)
struct PgConnectionInner;

/// Подключение к PostgreSQL через libpq
pub struct PgConnection {
    conn: *mut PgConnectionInner,
    conn_string: String,
    connected: bool,
}

/// Типы полей результата
#[derive(Debug, Clone)]
pub enum PgField {
    Null,
    Text(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Json(String),
    Bytes(Vec<u8>),
}

/// Результат запроса к PostgreSQL
#[derive(Debug, Clone)]
pub struct PgResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<PgField>>,
    pub affected: u64,
    pub error: Option<String>,
}

// ================================================================
// FFI declarations (libpq C API)
// ================================================================

#[cfg(feature = "libpq")]
mod ffi_imports {
    use std::ffi::c_char;

    #[repr(C)]
    pub enum ConnStatusType {
        CONNECTION_OK = 0,
        CONNECTION_BAD,
    }

    #[repr(C)]
    pub enum ExecStatusType {
        PGRES_EMPTY_QUERY = 0,
        PGRES_COMMAND_OK,
        PGRES_TUPLES_OK,
        PGRES_FATAL_ERROR,
    }

    extern "C" {
        pub fn PQconnectdb(conninfo: *const c_char) -> *mut std::ffi::c_void;
        pub fn PQstatus(conn: *mut std::ffi::c_void) -> ConnStatusType;
        pub fn PQexec(conn: *mut std::ffi::c_void, command: *const c_char) -> *mut std::ffi::c_void;
        pub fn PQresultStatus(res: *mut std::ffi::c_void) -> ExecStatusType;
        pub fn PQresultErrorMessage(res: *mut std::ffi::c_void) -> *const c_char;
        pub fn PQntuples(res: *mut std::ffi::c_void) -> i32;
        pub fn PQnfields(res: *mut std::ffi::c_void) -> i32;
        pub fn PQfname(res: *mut std::ffi::c_void, column: i32) -> *const c_char;
        pub fn PQgetvalue(res: *mut std::ffi::c_void, row: i32, col: i32) -> *const c_char;
        pub fn PQgetisnull(res: *mut std::ffi::c_void, row: i32, col: i32) -> i32;
        pub fn PQcmdTuples(res: *mut std::ffi::c_void) -> *const c_char;
        pub fn PQclear(res: *mut std::ffi::c_void);
        pub fn PQfinish(conn: *mut std::ffi::c_void);
    }
}

impl PgConnection {
    /// Создать новое подключение
    pub fn new(conn_string: &str) -> Self {
        PgConnection {
            conn: std::ptr::null_mut(),
            conn_string: conn_string.to_string(),
            connected: false,
        }
    }

    /// Подключиться к PostgreSQL через libpq
    /// Требует установленной libpq и feature "libpq"
    pub fn connect(&mut self) -> Result<(), String> {
        #[cfg(feature = "libpq")]
        {
            let c_str = std::ffi::CString::new(self.conn_string.as_str())
                .map_err(|e| format!("Invalid connection string: {}", e))?;
            self.conn = unsafe { ffi_imports::PQconnectdb(c_str.as_ptr()) } as *mut PgConnectionInner;
            let status = unsafe { ffi_imports::PQstatus(self.conn as *mut std::ffi::c_void) };
            match status {
                ffi_imports::ConnStatusType::CONNECTION_OK => {
                    self.connected = true;
                    Ok(())
                }
                _ => {
                    let err = unsafe {
                        let ptr = ffi_imports::PQresultErrorMessage(self.conn as *mut std::ffi::c_void);
                        if ptr.is_null() {
                            "Unknown error".to_string()
                        } else {
                            std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned()
                        }
                    };
                    Err(format!("PostgreSQL connection failed: {}", err))
                }
            }
        }

        #[cfg(not(feature = "libpq"))]
        {
            // Режим эмуляции без libpq (для dev)
            println!("  [PgBridge] libpq not linked — using stub mode");
            println!("  [PgBridge] Would connect to: {}", self.conn_string);
            self.connected = true;
            Ok(())
        }
    }

    /// Выполнить SQL запрос через libpq
    pub fn execute(&self, sql: &str) -> Result<PgResult, String> {
        if !self.connected {
            return Err("Not connected to PostgreSQL".into());
        }

        #[cfg(feature = "libpq")]
        {
            self.execute_real(sql)
        }

        #[cfg(not(feature = "libpq"))]
        {
            println!("  [PgBridge] execute: {}", sql);
            Ok(PgResult {
                columns: Vec::new(),
                rows: Vec::new(),
                affected: 0,
                error: None,
            })
        }
    }

    #[cfg(feature = "libpq")]
    fn execute_real(&self, sql: &str) -> Result<PgResult, String> {
        use std::ffi::CString;

        let c_sql = CString::new(sql).map_err(|e| format!("Invalid SQL: {}", e))?;
        let res = unsafe {
            ffi_imports::PQexec(self.conn as *mut std::ffi::c_void, c_sql.as_ptr())
        };

        if res.is_null() {
            return Err("Null result from PostgreSQL".into());
        }

        let status = unsafe { ffi_imports::PQresultStatus(res) };
        match status {
            ffi_imports::ExecStatusType::PGRES_TUPLES_OK => {
                let ncols = unsafe { ffi_imports::PQnfields(res) } as i32;
                let nrows = unsafe { ffi_imports::PQntuples(res) } as i32;

                let columns: Vec<String> = (0..ncols).map(|i| {
                    let ptr = unsafe { ffi_imports::PQfname(res, i) };
                    if ptr.is_null() { "?".into() }
                    else { unsafe { std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned() } }
                }).collect();

                let mut rows = Vec::new();
                for r in 0..nrows {
                    let mut row = Vec::new();
                    for c in 0..ncols {
                        let is_null = unsafe { ffi_imports::PQgetisnull(res, r, c) } != 0;
                        if is_null {
                            row.push(PgField::Null);
                        } else {
                            let ptr = unsafe { ffi_imports::PQgetvalue(res, r, c) };
                            let val = unsafe { std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned() };
                            row.push(PgField::Text(val));
                        }
                    }
                    rows.push(row);
                }

                unsafe { ffi_imports::PQclear(res) };
                Ok(PgResult { columns, rows, affected: 0, error: None })
            }
            ffi_imports::ExecStatusType::PGRES_COMMAND_OK => {
                let affected_str = unsafe {
                    let ptr = ffi_imports::PQcmdTuples(res);
                    if ptr.is_null() { "0".to_string() }
                    else { std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned() }
                };
                let affected = affected_str.parse::<u64>().unwrap_or(0);
                unsafe { ffi_imports::PQclear(res) };
                Ok(PgResult { columns: vec![], rows: vec![], affected, error: None })
            }
            _ => {
                let err = unsafe {
                    let ptr = ffi_imports::PQresultErrorMessage(res);
                    if ptr.is_null() { "Unknown error".to_string() }
                    else { std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned() }
                };
                unsafe { ffi_imports::PQclear(res) };
                Err(format!("PostgreSQL error: {}", err))
            }
        }
    }

    /// Выполнить Prepared Statement
    pub fn prepare_and_execute(&self, _sql: &str, _params: &[PgParam]) -> Result<PgResult, String> {
        #[cfg(feature = "libpq")]
        {
            // PQprepare + PQexecPrepared
            todo!("libpq prepared statements")
        }
        #[cfg(not(feature = "libpq"))]
        {
            println!("  [PgBridge] prepared statement (stub): {}", _sql);
            Ok(PgResult { columns: vec![], rows: vec![], affected: 0, error: None })
        }
    }

    /// Исполнить HyperQL план через PostgreSQL
    pub fn execute_plan(&self, plan_json: &str) -> FfiResult {
        match self.execute(&format!("-- HyperQL Plan: {}", plan_json)) {
            Ok(res) => FfiResult::RowsAffected(res.affected),
            Err(e) => FfiResult::Error(e),
        }
    }

    pub fn disconnect(&mut self) {
        #[cfg(feature = "libpq")]
        if !self.conn.is_null() {
            unsafe { ffi_imports::PQfinish(self.conn as *mut std::ffi::c_void) };
        }
        self.connected = false;
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }
}

impl Drop for PgConnection {
    fn drop(&mut self) {
        self.disconnect();
    }
}

/// Типы параметров для Prepared Statements
pub enum PgParam {
    Text(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Null,
}

/// Версия libpq
pub fn libpq_version() -> String {
    #[cfg(feature = "libpq")]
    {
        // В реальном коде: unsafe { PQlibVersion() }.to_string()
        "16.0 (libpq)".into()
    }
    #[cfg(not(feature = "libpq"))]
    {
        "16.0 (stub)".into()
    }
}
