# HyperQL Functions (планируется)

## Агрегатные функции

```hyperql
FIND orders SHOW COUNT(id), SUM(total), AVG(amount)
```

## Строковые функции

```hyperql
FIND users WHERE UPPER(name) = "ALEX"
FIND users SHOW LOWER(email)
```

## Дата/время

```hyperql
FIND orders WHERE YEAR(created) = 2026
FIND logs WHERE created > NOW() - 7 DAYS
```

## AI функции

```hyperql
-- Векторный поиск
FIND products
WHERE embedding NEAR [0.1, 0.3, 0.8, ...]
LIMIT 5

-- Текстовый анализ
ANALYZE reviews
EXPLAIN sentiment

-- Кластеризация данных
ANALYZE customers
CLUSTER BY spending, age
```

## Гео-функции

```hyperql
FIND stores
WHERE location NEAR "51.5, -0.1"
DISTANCE < 10km

FIND routes
WHERE path CROSSES geopolygon
```

*Функции будут реализованы в HyperQL v0.5+*
