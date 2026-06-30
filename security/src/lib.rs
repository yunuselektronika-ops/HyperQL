pub use hyperql_core::security::{
    SecurityEngine, Role, Permission, AccessLevel, AuditEntry,
};

use hyperql_core::ast::Statement;

pub struct SecurityManager {
    engine: SecurityEngine,
}

impl SecurityManager {
    pub fn new() -> Self {
        SecurityManager {
            engine: SecurityEngine::new(),
        }
    }

    pub fn engine(&self) -> &SecurityEngine {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut SecurityEngine {
        &mut self.engine
    }

    pub fn apply_statement(&mut self, statement: &Statement) -> Result<String, String> {
        match statement {
            Statement::Allow(allow) => {
                let access = match &allow.permission {
                    hyperql_core::ast::Permission::Read => AccessLevel::Read,
                    hyperql_core::ast::Permission::Write => AccessLevel::Write,
                };
                self.engine.grant(&allow.role, access, &allow.target)?;
                self.engine.log("system", "ALLOW", &allow.target, true, &format!("GRANT {:?} TO {}", allow.permission, allow.role));
                Ok(format!("Granted {:?} access to '{}' for role '{}'", allow.permission, allow.target, allow.role))
            }
            Statement::Deny(deny) => {
                self.engine.deny(&deny.role, &deny.target)?;
                self.engine.log("system", "DENY", &deny.target, true, &format!("DENY TO {}", deny.role));
                Ok(format!("Denied access to '{}' for role '{}'", deny.target, deny.role))
            }
            _ => Err("Statement is not a security operation".to_string()),
        }
    }

    pub fn check_query_access(&self, role: &str, target: &str, is_write: bool) -> bool {
        if is_write {
            self.engine.can_write(role, target)
        } else {
            self.engine.can_read(role, target)
        }
    }

    pub fn filter_columns(&self, role: &str, target: &str, columns: &[String]) -> Result<Vec<String>, String> {
        self.engine.allowed_columns(role, target, columns)
    }

    pub fn get_audit_log(&self) -> &[AuditEntry] {
        self.engine.get_audit_log()
    }
}

impl Default for SecurityManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyperql_core::ast::{AllowStatement, DenyStatement};

    #[test]
    fn test_security_manager_new() {
        let sm = SecurityManager::new();
        assert!(sm.engine().can_read("admin", "any_table"));
    }

    #[test]
    fn test_apply_allow_statement() {
        let mut sm = SecurityManager::new();
        use hyperql_core::ast::Permission;
        sm.engine_mut().create_role("analyst");
        let stmt = Statement::Allow(AllowStatement {
            role: "analyst".into(),
            permission: Permission::Read,
            target: "reports".into(),
        });
        let result = sm.apply_statement(&stmt).unwrap();
        assert!(result.contains("analyst"));
        assert!(sm.engine().can_read("analyst", "reports"));
    }

    #[test]
    fn test_apply_deny_statement() {
        let mut sm = SecurityManager::new();
        sm.engine_mut().create_role("intern");
        sm.engine_mut().grant("intern", AccessLevel::Read, "public").unwrap();

        let stmt = Statement::Deny(DenyStatement {
            role: "intern".into(),
            target: "salary".into(),
        });
        sm.apply_statement(&stmt).unwrap();
        assert!(!sm.engine().can_read("intern", "salary"));
    }

    #[test]
    fn test_check_query_access() {
        let mut sm = SecurityManager::new();
        sm.engine_mut().create_role("reader");
        sm.engine_mut().grant("reader", AccessLevel::Read, "docs").unwrap();

        assert!(sm.check_query_access("reader", "docs", false));
        assert!(!sm.check_query_access("reader", "docs", true));
    }

    #[test]
    fn test_applying_non_security_statement() {
        let mut sm = SecurityManager::new();
        let stmt = Statement::Create(hyperql_core::ast::CreateStatement {
            name: "test".into(),
            fields: vec![],
        });
        let result = sm.apply_statement(&stmt);
        assert!(result.is_err());
    }

    #[test]
    fn test_audit_logging() {
        let mut sm = SecurityManager::new();
        use hyperql_core::ast::Permission;
        sm.engine_mut().create_role("dev");
        let stmt = Statement::Allow(AllowStatement {
            role: "dev".into(),
            permission: Permission::Write,
            target: "dev_db".into(),
        });
        sm.apply_statement(&stmt).unwrap();
        assert_eq!(sm.get_audit_log().len(), 1);
    }

    #[test]
    fn test_filter_columns() {
        let mut sm = SecurityManager::new();
        sm.engine_mut().create_role("viewer");
        sm.engine_mut().grant_columns("viewer", AccessLevel::Read, "users",
            &["name".into(), "email".into()]).unwrap();

        let cols = sm.filter_columns("viewer", "users",
            &["name".into(), "email".into(), "password".into()]).unwrap();
        assert_eq!(cols.len(), 2);
        assert!(!cols.contains(&"password".to_string()));
    }
}
