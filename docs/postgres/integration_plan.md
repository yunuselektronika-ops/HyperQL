# PostgreSQL Fork Integration Plan

## Цель

Постепенно заменить компоненты PostgreSQL на собственные, сохраняя
полную совместимость на каждом этапе.

---

## Фаза 0: Изучение (текущий этап)

**Что сделано:**
- PostgreSQL 17 склонирован в `/tmp/postgres`
- Изучена структура `src/backend/parser/`:
  - `gram.y` — грамматика SQL (bison)
  - `scan.l` — лексер (flex)
  - `parser.c` — точка входа парсера
  - `parse_*.c` — вспомогательные функции парсинга
- Изучен Query Optimizer: `src/backend/optimizer/`
  - `path/` — планирование путей выполнения
  - `plan/` — создание плана
  - `prep/` — подготовка запросов
  - `geqo/` — генетический оптимизатор
  - `util/` — утилиты

---

## Фаза 1: Внешняя обёртка (v0.1 — v0.2)

**Архитектура:**

```
[Клиент] → HyperQL CLI → HyperQL Parser (Rust)
                              ↓
                         HyperQL → SQL converter
                              ↓
                    [PostgreSQL через libpq]
```

**Схема работы:**
1. Пользователь пишет HyperQL
2. Rust parser преобразует в AST
3. План выполнения оптимизируется
4. Конвертер генерирует PostgreSQL SQL
5. SQL отправляется в PostgreSQL через драйвер

**Инструменты:**
- `rust-postgres` или `pgx` для взаимодействия
- CLI подключается к любому PostgreSQL серверу

---

## Фаза 2: Замена парсера PostgreSQL (v0.3 — v0.5)

### Цель

Заменить `gram.y` и `parser.c` на Rust-парсер HyperQL.

### Файлы для замены

```
src/backend/parser/
├── gram.y          → hyperql_grammar.rust
├── scan.l          → hyperql_lexer.rust
├── parser.c        → hyperql_parser.rust
├── parse_clause.c  → hyperql_clause.rust
├── parse_expr.c    → hyperql_expr.rust
└── parse_type.c    → hyperql_types.rust
```

### Стратегия

1. **Создать C/Rust FFI слой:**
   - Rust функции экспортируются через C ABI
   - PostgreSQL вызывает Rust parser вместо bison

2. **Точка входа в PostgreSQL:**

```c
// src/backend/parser/parser.c
List *raw_parser(const char *str) {
    if (is_hyperql(str)) {
        return hyperql_parse(str);  // вызов Rust
    }
    return legacy_sql_parse(str);   // старый парсер
}
```

3. **Rust → PostgreSQL AST:**

HyperQL AST → преобразуется в PostgreSQL `List *` узлов (`NodeTag`):

```rust
// ffi.rs
#[no_mangle]
pub extern "C" fn hyperql_parse(input: *const c_char) -> *mut c_void {
    let stmt = parse_hyperql(input);
    // конвертировать в PostgreSQL Node tree
    convert_to_postgres_ast(stmt)
}
```

### Необходимые изменения PostgreSQL

1. `src/include/nodes/parsenodes.h` — наши узлы или расширение существующих
2. `src/backend/parser/parser.c` — точка входа
3. `src/backend/parser/gram.y` — оставить для обратной совместимости
4. Build system (Makefile/meson.build) — добавить Rust compilation

---

## Фаза 3: Собственный Optimizer (v0.5 — v0.8)

### Схема

```
HyperQL
  ↓
HyperQL Optimizer (Rust)
  ↓
  ├── AI Query Planner
  ├── Index Advisor
  ├── Statistics Collector
  └── Cost Estimator
  ↓
PostgreSQL Optimizer (или прямой Executor)
```

### Компоненты

**1. AI Query Planner**
- Анализ паттернов запросов
- Предсказание selectivity
- Автоматический выбор join strategy

**2. Index Advisor**
- Мониторинг seq scans
- Рекомендации по индексам
- Авто-создание индексов (через `OPTIMIZE DATABASE AUTO`)

**3. Statistics Collector**
- Сбор статистик в реальном времени
- Гистограммы распределения данных
- Frequency analysis

**4. Cost Estimator**
- Стоимость seq scan vs index scan
- Стоимость join методов
- Memory usage prediction

---

## Фаза 4: Storage Engine (v0.8 — v1.0)

**Опционально**: если PostgreSQL storage не устраивает.

### Пути развития

**Вариант A: pgx-extension**
- Расширение PostgreSQL через pgx
- HyperQL как расширение с новыми типами
- Минимальные изменения ядра

**Вариант B: Новый storage на Rust**
- Собственный Storage Engine на Rust
- Columnar + Row storage
- Автоматическое сжатие
- Замена PostgreSQL storage layer через API

---

## Фаза 5: HyperQL Native (v1.0+)

```
┌─────────────────────────────┐
│       HyperQL Database      │
├─────────────────────────────┤
│  HyperQL Language Runtime   │
│  (Rust)                     │
├─────────────────────────────┤
│  HyperQL Query Engine       │
│  (Rust + LLVM JIT)          │
├─────────────────────────────┤
│  HyperQL Storage Engine     │
│  (Rust, собственный)        │
├─────────────────────────────┤
│  Distributed Cluster Layer  │
│  (Rust, Raft protocol)      │
├─────────────────────────────┤
│  AI/ML Inference Engine     │
│  (ONNX Runtime)             │
└─────────────────────────────┘
```

---

## Сборка форка

```bash
# 1. Клонировать официальный репозиторий
git clone https://github.com/postgres/postgres.git hyperql-postgres
cd hyperql-postgres

# 2. Создать ветку HyperQL
git checkout -b hyperql-v0.1

# 3. Добавить Rust подсистему в build
#    (через cargo + meson integration)

# 4. Собрать
./configure --with-rust
make -j$(nproc)
make install
```

---

## Тестирование интеграции

```bash
# 1. Запустить PostgreSQL
pg_ctl start -D data

# 2. Подключиться через HyperQL CLI
cd hyperql/cli
cargo run

# 3. В CLI:
hyperql> .connect localhost:5432
hyperql> CREATE users { name: text, age: number }
hyperql> ADD users { name: "Test", age: 25 }
hyperql> FIND users WHERE age > 18
```

---

## Текущий статус (2026-06-29)

- [x] PostgreSQL 17 склонирован и изучен
- [x] HyperQL Parser v0.1 на Rust (лексер + грамматика)
- [x] HyperQL → SQL конвертер
- [x] HyperQL CLI v0.1
- [ ] Rust FFI слой для PostgreSQL
- [ ] Замена gram.y на Rust парсер
- [ ] HyperQL Optimizer в PostgreSQL
- [ ] Собственный Storage Engine
