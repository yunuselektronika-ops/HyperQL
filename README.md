# HyperQL

HyperQL — СУБД нового поколения на базе PostgreSQL fork.

Главная идея: пользователь описывает задачу простым языком, а база сама выбирает лучший способ выполнения.

## Быстрый старт

```bash
# TODO
```

## Пример

```hyperql
FIND users
WHERE age > 18
SHOW name, email
SORT name ASC
```

## Этапы

- **Alpha 0.1**: Fork PostgreSQL, HyperQL Parser, базовые запросы
- **Beta 0.5**: Новый Optimizer, автоиндексы, JSON
- **Release 1.0**: Полноценная СУБД, кластер, AI функции

## Лицензия

TBD
