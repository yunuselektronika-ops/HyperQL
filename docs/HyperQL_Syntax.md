# HyperQL Language Specification v0.1

## 1. Introduction

HyperQL is a modern query language designed to be more readable and intuitive
than SQL while maintaining full compatibility with PostgreSQL.

### Design Principles

- **Human-first**: Commands read like English sentences
- **Progressive**: Simple queries are simple, complex queries are possible
- **Safe**: Destructive operations require explicit intent
- **Intelligent**: Built-in optimization recommendations

---

## 2. Lexical Structure

### Comments

```hyperql
-- Single line comment
```

### Identifiers

```
[a-zA-Z_][a-zA-Z0-9_]*
```

Table and field names are case-insensitive.

### String Literals

```hyperql
"double quoted string"
'single quoted string'
```

### Number Literals

```hyperql
42
3.14
-7
```

### Boolean Literals

```hyperql
true
false
```

---

## 3. Data Types

| Type | Description | PostgreSQL Mapping |
|------|-------------|-------------------|
| `text` | Variable-length text | TEXT |
| `number` | Numeric value | NUMERIC |
| `bool` | Boolean | BOOLEAN |
| `email` | Email address | TEXT (with validation) |
| `phone` | Phone number | TEXT (with validation) |
| `money` | Monetary amount | NUMERIC(12,2) |
| `date` | Calendar date | DATE |
| `datetime` | Date and time | TIMESTAMP |
| `json` | JSON data | JSONB |
| `geo` | Geographic point | POINT (PostGIS) |
| `vector` | Vector embedding | VECTOR (pgvector) |
| `image` | Binary image data | BYTEA |
| `uuid` | UUID identifier | UUID |
| `url` | URL string | TEXT (with validation) |
| `ip` | IP address | INET |
| `color` | Hex color code | TEXT (with validation) |

---

## 4. Data Definition

### CREATE

```hyperql
CREATE table_name
{
    field_name: field_type,
    field_name: field_type,
    ...
}
```

Examples:

```hyperql
CREATE users
{
    name: text,
    age: number,
    email: email,
    active: bool
}

CREATE products
{
    name: text,
    price: money,
    tags: json,
    location: geo
}
```

### DROP

```hyperql
DROP table_name
```

### ALTER

```hyperql
ALTER table_name ADD field_name: field_type
```

---

## 5. Data Manipulation

### ADD (INSERT)

```hyperql
ADD table_name
{
    field: value,
    field: value,
    ...
}
```

Examples:

```hyperql
ADD users
{
    name: "Alice",
    age: 30,
    email: "alice@example.com"
}
```

### UPDATE

```hyperql
UPDATE table_name
SET field = value
WHERE condition
```

Example:

```hyperql
UPDATE users
SET age = 31
WHERE name = "Alice"
```

### DELETE

```hyperql
DELETE table_name
WHERE condition
```

---

## 6. Queries

### FIND (SELECT)

```hyperql
FIND table_name
[WHERE condition]
[SHOW field, field, ...]
[SORT field [ASC|DESC]]
[LIMIT n]
[OFFSET n]
```

Examples:

```hyperql
-- Simple select all
FIND users

-- With filter
FIND users WHERE age > 18

-- Select specific fields
FIND users SHOW name, email

-- Full query
FIND users
WHERE age > 18
SHOW name, email
SORT age DESC
LIMIT 10

-- Boolean shorthand
FIND users WHERE active
```

---

## 7. Conditions

### Comparison Operators

| Operator | Meaning |
|----------|---------|
| `=` | Equal |
| `!=` | Not equal |
| `<` | Less than |
| `>` | Greater than |
| `<=` | Less than or equal |
| `>=` | Greater than or equal |

### Logical Operators

```hyperql
AND
OR
NOT
```

### Special Conditions

```hyperql
-- BETWEEN
WHERE age BETWEEN 18 AND 65

-- IN
WHERE status IN ("active", "pending")

-- LIKE
WHERE name LIKE "A%"

-- NULL check
WHERE email = null
```

### Boolean shorthand

```hyperql
WHERE active           -- same as: WHERE active = true
WHERE NOT active       -- same as: WHERE active = false
```

---

## 8. Security

### ALLOW

```hyperql
ALLOW role READ table_name
ALLOW role WRITE table_name
```

### DENY

```hyperql
DENY role table_name
```

Examples:

```hyperql
ALLOW employee READ customers
ALLOW admin WRITE users
DENY public salary
```

---

## 9. Database Administration

### OPTIMIZE

```hyperql
OPTIMIZE DATABASE AUTO
OPTIMIZE table_name
```

### ANALYZE

```hyperql
ANALYZE table_name
ANALYZE table_name EXPLAIN description
```

---

## 10. Cluster Management

```hyperql
CREATE CLUSTER
NODE node_name
NODE node_name
...
```

Example:

```hyperql
CREATE CLUSTER
NODE europe
NODE asia
NODE america
```

---

## 11. Grammar (EBNF)

```ebnf
query           = statement (";" statement)*
                ;

statement       = create_stmt
                | drop_stmt
                | alter_stmt
                | add_stmt
                | update_stmt
                | delete_stmt
                | find_stmt
                | allow_stmt
                | deny_stmt
                | optimize_stmt
                | analyze_stmt
                | cluster_stmt
                ;

create_stmt     = "CREATE" identifier "{" field_def ("," field_def)* "}" ;
field_def       = identifier ":" type ;
type            = "text" | "number" | "bool" | "email" | "phone"
                | "money" | "date" | "datetime" | "json" | "geo"
                | "vector" | "image" | "uuid" | "url" | "ip" | "color"
                ;

drop_stmt       = "DROP" identifier ;

alter_stmt      = "ALTER" identifier "ADD" field_def ;

add_stmt        = "ADD" identifier "{" kv_pair ("," kv_pair)* "}" ;
kv_pair         = identifier ":" value ;

update_stmt     = "UPDATE" identifier "SET" set_pair ("," set_pair)*
                  ["WHERE" condition] ;
set_pair        = identifier "=" value ;

delete_stmt     = "DELETE" identifier ["WHERE" condition] ;

find_stmt       = "FIND" identifier
                  ["WHERE" condition]*
                  ["SHOW" id_list]*
                  ["SORT" identifier ("ASC"|"DESC")]*
                  ["LIMIT" number]*
                  ["OFFSET" number]*
                ;

condition       = condition ("AND"|"OR") condition
                | "NOT" condition
                | "(" condition ")"
                | identifier op value
                | identifier "BETWEEN" value "AND" value
                | identifier "IN" "(" value ("," value)* ")"
                | identifier "LIKE" string
                | identifier "=" "null"
                | identifier    -- boolean shorthand
                ;

op              = "=" | "!=" | "<" | ">" | "<=" | ">=" ;

allow_stmt      = "ALLOW" identifier ("READ"|"WRITE") identifier ;
deny_stmt       = "DENY" identifier identifier ;

optimize_stmt   = "OPTIMIZE" ("DATABASE"|identifier) ("AUTO"|"ANALYZE")? ;
analyze_stmt    = "ANALYZE" identifier ["EXPLAIN" ...] ;
cluster_stmt    = "CREATE" "CLUSTER" ("NODE" identifier)+ ;

id_list         = identifier ("," identifier)* ;
identifier      = [a-zA-Z_][a-zA-Z0-9_]* ;
value           = string | number | bool | "null" ;
string          = '"' ... '"' | "'" ... "'" ;
number          = [0-9]+ ("." [0-9]+)? ;
bool            = "true" | "false" ;
```

---

## 12. Reserved Keywords

```
FIND, CREATE, ADD, DROP, ALTER, UPDATE, DELETE,
SHOW, WHERE, SORT, ASC, DESC, LIMIT, OFFSET,
SET, AND, OR, NOT, LIKE, IN, BETWEEN,
ALLOW, DENY, READ, WRITE,
OPTIMIZE, DATABASE, AUTO, ANALYZE, EXPLAIN,
CLUSTER, NODE, TABLE,
NULL, TRUE, FALSE,
text, number, bool, email, phone, money,
date, datetime, json, geo, vector, image,
uuid, url, ip, color
```

---

*HyperQL Language Specification v0.1 — 2026*
