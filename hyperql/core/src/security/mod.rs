

/// Security Engine — проверка прав доступа, аудит, Row-Level Security
pub struct SecurityEngine {
    roles: std::collections::HashMap<String, Role>,
    audit_log: Vec<AuditEntry>,
}

#[derive(Debug, Clone)]
pub struct Role {
    pub name: String,
    pub permissions: Vec<Permission>,
}

#[derive(Debug, Clone)]
pub struct Permission {
    pub target: String,
    pub access: AccessLevel,
    pub columns: Option<Vec<String>>,
    pub condition: Option<String>, // Row-Level Security: "department = user_department"
}

#[derive(Debug, Clone, PartialEq)]
pub enum AccessLevel {
    None,
    Read,
    Write,
    Full,
}

#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub timestamp: String,
    pub user: String,
    pub action: String,
    pub target: String,
    pub allowed: bool,
    pub details: String,
}

impl SecurityEngine {
    pub fn new() -> Self {
        let mut roles = std::collections::HashMap::new();
        roles.insert("admin".into(), Role {
            name: "admin".into(),
            permissions: vec![Permission {
                target: "*".into(),
                access: AccessLevel::Full,
                columns: None,
                condition: None,
            }],
        });
        SecurityEngine {
            roles,
            audit_log: Vec::new(),
        }
    }

    // ================================================================
    // Role Management
    // ================================================================

    pub fn create_role(&mut self, name: &str) {
        self.roles.entry(name.to_string()).or_insert(Role {
            name: name.to_string(),
            permissions: Vec::new(),
        });
    }

    pub fn drop_role(&mut self, name: &str) {
        self.roles.remove(name);
    }

    pub fn role_exists(&self, name: &str) -> bool {
        self.roles.contains_key(name)
    }

    pub fn list_roles(&self) -> Vec<String> {
        self.roles.keys().cloned().collect()
    }

    // ================================================================
    // Permission Management
    // ================================================================

    /// ALLOW role READ|WRITE target
    pub fn grant(&mut self, role_name: &str, access: AccessLevel, target: &str) -> Result<(), String> {
        let role = self.roles.get_mut(role_name).ok_or_else(|| format!("Role '{}' not found", role_name))?;
        // Удаляем существующее разрешение на этот target
        role.permissions.retain(|p| p.target != target);
        role.permissions.push(Permission {
            target: target.to_string(),
            access,
            columns: None,
            condition: None,
        });
        Ok(())
    }

    /// ALLOW role READ target.columns
    pub fn grant_columns(&mut self, role_name: &str, access: AccessLevel, target: &str, columns: &[String]) -> Result<(), String> {
        let role = self.roles.get_mut(role_name).ok_or_else(|| format!("Role '{}' not found", role_name))?;
        role.permissions.push(Permission {
            target: target.to_string(),
            access,
            columns: Some(columns.to_vec()),
            condition: None,
        });
        Ok(())
    }

    /// DENY role target
    pub fn deny(&mut self, role_name: &str, target: &str) -> Result<(), String> {
        let role = self.roles.get_mut(role_name).ok_or_else(|| format!("Role '{}' not found", role_name))?;
        role.permissions.retain(|p| p.target != target);
        role.permissions.push(Permission {
            target: target.to_string(),
            access: AccessLevel::None,
            columns: None,
            condition: None,
        });
        Ok(())
    }

    // ================================================================
    // Authorization checks
    // ================================================================

    /// Проверить, имеет ли роль доступ на чтение target
    pub fn can_read(&self, role_name: &str, target: &str) -> bool {
        self.check_access(role_name, target, &AccessLevel::Read)
    }

    /// Проверить, имеет ли роль доступ на запись target
    pub fn can_write(&self, role_name: &str, target: &str) -> bool {
        self.check_access(role_name, target, &AccessLevel::Write)
    }

    fn check_access(&self, role_name: &str, target: &str, required: &AccessLevel) -> bool {
        let role = match self.roles.get(role_name) {
            Some(r) => r,
            None => return false,
        };

        // Admin has full access
        if role.name == "admin" {
            return true;
        }

        for perm in &role.permissions {
            if perm.target == "*" {
                return true;
            }
            if perm.target == target {
                match required {
                    AccessLevel::Read => {
                        if perm.access == AccessLevel::Read || perm.access == AccessLevel::Write || perm.access == AccessLevel::Full {
                            return true;
                        }
                    }
                    AccessLevel::Write => {
                        if perm.access == AccessLevel::Write || perm.access == AccessLevel::Full {
                            return true;
                        }
                    }
                    AccessLevel::Full => {
                        if perm.access == AccessLevel::Full {
                            return true;
                        }
                    }
                    AccessLevel::None => return false,
                }
            }
        }
        false
    }

    /// Проверить доступ к колонкам (Column-Level Security)
    pub fn allowed_columns(&self, role_name: &str, target: &str, requested: &[String]) -> Result<Vec<String>, String> {
        let role = self.roles.get(role_name).ok_or_else(|| format!("Role '{}' not found", role_name))?;

        for perm in &role.permissions {
            if perm.target == target {
                if let Some(ref allowed) = perm.columns {
                    // Column-level: возвращаем только разрешённые колонки
                    let filtered: Vec<String> = requested.iter()
                        .filter(|c| allowed.contains(c))
                        .cloned()
                        .collect();
                    return Ok(filtered);
                }
            }
        }

        // Нет column-level restrictions
        Ok(requested.to_vec())
    }

    // ================================================================
    // Audit
    // ================================================================

    pub fn log(&mut self, user: &str, action: &str, target: &str, allowed: bool, details: &str) {
        self.audit_log.push(AuditEntry {
            timestamp: chrono_now(),
            user: user.to_string(),
            action: action.to_string(),
            target: target.to_string(),
            allowed,
            details: details.to_string(),
        });
    }

    pub fn get_audit_log(&self) -> &[AuditEntry] {
        &self.audit_log
    }

    pub fn clear_audit_log(&mut self) {
        self.audit_log.clear();
    }
}

fn chrono_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}", now.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_admin_has_full_access() {
        let engine = SecurityEngine::new();
        assert!(engine.can_read("admin", "any_table"));
        assert!(engine.can_write("admin", "any_table"));
    }

    #[test]
    fn test_grant_read() {
        let mut engine = SecurityEngine::new();
        engine.create_role("employee");
        engine.grant("employee", AccessLevel::Read, "customers").unwrap();
        assert!(engine.can_read("employee", "customers"));
        assert!(!engine.can_write("employee", "customers"));
    }

    #[test]
    fn test_grant_write() {
        let mut engine = SecurityEngine::new();
        engine.create_role("manager");
        engine.grant("manager", AccessLevel::Write, "orders").unwrap();
        assert!(engine.can_write("manager", "orders"));
    }

    #[test]
    fn test_deny() {
        let mut engine = SecurityEngine::new();
        engine.create_role("intern");
        engine.grant("intern", AccessLevel::Read, "public_data").unwrap();
        engine.deny("intern", "salary").unwrap();
        assert!(engine.can_read("intern", "public_data"));
        assert!(!engine.can_read("intern", "salary"));
    }

    #[test]
    fn test_column_level_security() {
        let mut engine = SecurityEngine::new();
        engine.create_role("hr");
        engine.grant_columns("hr", AccessLevel::Read, "employees",
            &["name".into(), "email".into(), "department".into()]).unwrap();

        let result = engine.allowed_columns("hr", "employees",
            &["name".into(), "email".into(), "salary".into()]).unwrap();
        assert!(result.contains(&"name".to_string()));
        assert!(result.contains(&"email".to_string()));
        assert!(!result.contains(&"salary".to_string()));
    }

    #[test]
    fn test_audit_log() {
        let mut engine = SecurityEngine::new();
        engine.log("alice", "SELECT", "users", true, "SELECT * FROM users");
        engine.log("bob", "DELETE", "orders", false, "DENIED: no permission");
        assert_eq!(engine.get_audit_log().len(), 2);
    }

    #[test]
    fn test_role_not_found() {
        let engine = SecurityEngine::new();
        assert!(!engine.can_read("ghost", "anything"));
    }
}
