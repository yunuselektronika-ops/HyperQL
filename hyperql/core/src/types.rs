// ======================================================================
// HyperQL Native Types — расширенная система типов
// ======================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum HyperQLType {
    // Базовые
    Text,
    Number,
    Bool,

    // HyperQL Native
    Email,
    Phone,
    Money {
        currency: Option<String>,
    },
    Date,
    DateTime,
    Timestamp,
    Json,
    JsonBinary,

    // Пространственные
    GeoPoint,
    GeoLine,
    GeoPolygon,

    // Векторные / AI
    Vector {
        dimensions: usize,
    },
    Image,
    AiEmbedding {
        model: Option<String>,
        dimensions: usize,
    },

    // Специальные
    Uuid,
    Url,
    IpAddress,
    MacAddress,
    ColorHex,
}

impl HyperQLType {
    /// Получить имя типа для отображения
    pub fn display_name(&self) -> &str {
        match self {
            HyperQLType::Text => "text",
            HyperQLType::Number => "number",
            HyperQLType::Bool => "bool",
            HyperQLType::Email => "email",
            HyperQLType::Phone => "phone",
            HyperQLType::Money { .. } => "money",
            HyperQLType::Date => "date",
            HyperQLType::DateTime => "datetime",
            HyperQLType::Timestamp => "timestamp",
            HyperQLType::Json => "json",
            HyperQLType::JsonBinary => "jsonb",
            HyperQLType::GeoPoint => "geo",
            HyperQLType::GeoLine => "geoline",
            HyperQLType::GeoPolygon => "geopolygon",
            HyperQLType::Vector { .. } => "vector",
            HyperQLType::Image => "image",
            HyperQLType::AiEmbedding { .. } => "ai_embedding",
            HyperQLType::Uuid => "uuid",
            HyperQLType::Url => "url",
            HyperQLType::IpAddress => "ip",
            HyperQLType::MacAddress => "mac",
            HyperQLType::ColorHex => "color",
        }
    }

    /// Конвертировать в PostgreSQL тип
    pub fn to_pg_type(&self) -> &str {
        match self {
            HyperQLType::Text => "TEXT",
            HyperQLType::Number => "NUMERIC",
            HyperQLType::Bool => "BOOLEAN",
            HyperQLType::Email => "TEXT",
            HyperQLType::Phone => "TEXT",
            HyperQLType::Money { .. } => "NUMERIC(12,2)",
            HyperQLType::Date => "DATE",
            HyperQLType::DateTime => "TIMESTAMP",
            HyperQLType::Timestamp => "TIMESTAMPTZ",
            HyperQLType::Json => "JSON",
            HyperQLType::JsonBinary => "JSONB",
            HyperQLType::GeoPoint => "POINT",
            HyperQLType::GeoLine => "LINE",
            HyperQLType::GeoPolygon => "POLYGON",
            HyperQLType::Vector { .. } => "VECTOR",
            HyperQLType::Image => "BYTEA",
            HyperQLType::AiEmbedding { dimensions, .. } => {
                let mut cache = VECTOR_CACHE.lock().unwrap();
                *cache.entry(*dimensions)
                    .or_insert_with(|| {
                        Box::leak(format!("VECTOR({})", dimensions).into_boxed_str())
                    })
            }
            HyperQLType::Uuid => "UUID",
            HyperQLType::Url => "TEXT",
            HyperQLType::IpAddress => "INET",
            HyperQLType::MacAddress => "MACADDR",
            HyperQLType::ColorHex => "TEXT",
        }
    }

    /// Тип требует расширения PostgreSQL?
    pub fn requires_extension(&self) -> Option<&str> {
        match self {
            HyperQLType::Vector { .. } | HyperQLType::AiEmbedding { .. } => Some("vector"),
            HyperQLType::GeoPoint | HyperQLType::GeoLine | HyperQLType::GeoPolygon => Some("postgis"),
            _ => None,
        }
    }

    /// Создать HyperQLType из имени типа (регистронезависимо)
    pub fn from_type_name(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "text" => Some(HyperQLType::Text),
            "number" => Some(HyperQLType::Number),
            "bool" | "boolean" => Some(HyperQLType::Bool),
            "email" => Some(HyperQLType::Email),
            "phone" => Some(HyperQLType::Phone),
            "money" => Some(HyperQLType::Money { currency: None }),
            "date" => Some(HyperQLType::Date),
            "datetime" => Some(HyperQLType::DateTime),
            "timestamp" => Some(HyperQLType::Timestamp),
            "json" => Some(HyperQLType::Json),
            "jsonb" => Some(HyperQLType::JsonBinary),
            "geo" | "geopoint" => Some(HyperQLType::GeoPoint),
            "geoline" => Some(HyperQLType::GeoLine),
            "geopolygon" => Some(HyperQLType::GeoPolygon),
            "uuid" => Some(HyperQLType::Uuid),
            "url" => Some(HyperQLType::Url),
            "ip" | "inet" | "ipaddress" => Some(HyperQLType::IpAddress),
            "mac" | "macaddress" | "macaddr" => Some(HyperQLType::MacAddress),
            "color" | "colorhex" => Some(HyperQLType::ColorHex),
            s if s.starts_with("vector") => {
                let dims = s.trim_start_matches("vector")
                    .trim_start_matches('(').trim_end_matches(')')
                    .parse::<usize>().unwrap_or(128);
                Some(HyperQLType::Vector { dimensions: dims })
            }
            _ => None,
        }
    }

    /// Валидация значения по типу
    pub fn validate(&self, value: &str) -> Result<(), String> {
        match self {
            HyperQLType::Email => {
                if value.contains('@') && value.contains('.') {
                    Ok(())
                } else {
                    Err(format!("Invalid email: {}", value))
                }
            }
            HyperQLType::Phone => {
                let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
                if digits.len() >= 7 && digits.len() <= 15 {
                    Ok(())
                } else {
                    Err(format!("Invalid phone number: {}", value))
                }
            }
            HyperQLType::Url => {
                if value.starts_with("http://") || value.starts_with("https://") {
                    Ok(())
                } else {
                    Err(format!("Invalid URL: {}", value))
                }
            }
            HyperQLType::IpAddress => {
                // Простая проверка IPv4
                let parts: Vec<&str> = value.split('.').collect();
                if parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
                    Ok(())
                } else {
                    Err(format!("Invalid IP address: {}", value))
                }
            }
            HyperQLType::ColorHex => {
                if value.starts_with('#') && value.len() == 7
                    && value[1..].chars().all(|c| c.is_ascii_hexdigit())
                {
                    Ok(())
                } else {
                    Err(format!("Invalid color hex: {}", value))
                }
            }
            HyperQLType::Uuid => {
                if value.len() == 36 && value.chars().filter(|&c| c == '-').count() == 4 {
                    Ok(())
                } else {
                    Err(format!("Invalid UUID: {}", value))
                }
            }
            _ => Ok(()),
        }
    }
}

use std::sync::LazyLock;
use std::sync::Mutex;
use std::collections::HashMap;

/// Кэш VECTOR(n) строк — каждая уникальная размерность ливается ровно один раз
static VECTOR_CACHE: LazyLock<Mutex<HashMap<usize, &'static str>>> = LazyLock::new(|| {
    Mutex::new(HashMap::new())
});

/// Зарегистрированные native-типы для токенизатора
pub fn native_type_keywords() -> Vec<&'static str> {
    vec![
        "text", "number", "bool",
        "email", "phone", "money",
        "date", "datetime", "timestamp",
        "json", "jsonb",
        "geo", "geoline", "geopolygon",
        "uuid", "url", "ip", "mac", "color",
        "vector", "image", "ai_embedding",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_email_validation() {
        assert!(HyperQLType::Email.validate("test@example.com").is_ok());
        assert!(HyperQLType::Email.validate("invalid").is_err());
    }

    #[test]
    fn test_phone_validation() {
        assert!(HyperQLType::Phone.validate("+7-999-123-4567").is_ok());
        assert!(HyperQLType::Phone.validate("123").is_err());
    }

    #[test]
    fn test_url_validation() {
        assert!(HyperQLType::Url.validate("https://example.com").is_ok());
        assert!(HyperQLType::Url.validate("ftp://bad").is_err());
    }

    #[test]
    fn test_color_validation() {
        assert!(HyperQLType::ColorHex.validate("#FF0000").is_ok());
        assert!(HyperQLType::ColorHex.validate("#GGG").is_err());
    }

    #[test]
    fn test_vector_type() {
        let t = HyperQLType::Vector { dimensions: 128 };
        assert_eq!(t.display_name(), "vector");
        assert_eq!(t.to_pg_type(), "VECTOR");
        assert_eq!(t.requires_extension(), Some("vector"));
    }

    #[test]
    fn test_money_type() {
        let t = HyperQLType::Money { currency: Some("USD".into()) };
        assert_eq!(t.display_name(), "money");
        assert_eq!(t.to_pg_type(), "NUMERIC(12,2)");
    }

    #[test]
    fn test_geo_requires_extension() {
        assert_eq!(HyperQLType::GeoPoint.requires_extension(), Some("postgis"));
    }
}
