use std::io::{self, Write, BufRead};
use hyperql::HyperQL;

fn main() {
    println!("╔══════════════════════════════════════════╗");
    println!("║     HyperQL Database v0.1.0              ║");
    println!("║     Новый язык запросов нового поколения ║");
    println!("╚══════════════════════════════════════════╝");
    println!("Введите HELP для списка команд");
    println!("Введите EXIT для выхода");
    println!();

    let mut hyperql = HyperQL::new();

    loop {
        print!("hyperql> ");
        io::stdout().flush().unwrap();

        let mut input = String::new();
        match io::stdin().lock().read_line(&mut input) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                eprintln!("Ошибка ввода: {}", e);
                break;
            }
        }

        let input = input.trim();

        if input.is_empty() {
            continue;
        }

        match input.to_uppercase().as_str() {
            "EXIT" | "QUIT" => {
                println!("До свидания!");
                break;
            }
            "HELP" => {
                print_help();
                continue;
            }
            _ => {}
        }

        match hyperql.process(input) {
            Ok(result) => {
                println!("\n✓ HyperQL: {}", result.statement);
                println!("  SQL:    {}", result.sql);
            }
            Err(e) => {
                println!("\n✗ Ошибка: {}", e);
            }
        }
        println!();
    }
}

fn print_help() {
    println!("\n=== HyperQL Справка ===");
    println!();
    println!("  CREATE <имя> {{ поле: тип, ... }}   — создать таблицу");
    println!("  DROP <имя>                          — удалить таблицу");
    println!("  ADD <имя> {{ поле: значение, ... }}  — добавить запись");
    println!("  FIND <имя> [WHERE ...] [SHOW ...]    — поиск");
    println!("    [SORT поле [ASC|DESC]] [LIMIT n]");
    println!("  UPDATE <имя> SET поле = значение");
    println!("    [WHERE условие]                    — обновить");
    println!("  DELETE <имя> [WHERE условие]         — удалить");
    println!("  ALLOW <роль> READ|WRITE <таблица>    — права доступа");
    println!("  DENY <роль> <таблица>                — запрет");
    println!("  OPTIMIZE DATABASE AUTO               — оптимизация");
    println!("  ANALYZE <таблица> [EXPLAIN ...]      — анализ");
    println!("  CREATE CLUSTER NODE <имя> ...         — кластер");
    println!();
    println!("Типы данных: text, number, bool, email, date, datetime, json");
    println!("Операторы: =, !=, <, >, <=, >=");
    println!("Логические: AND, OR, NOT");
    println!("Комментарии: -- ...");
    println!();
    println!("Пример:");
    println!("  CREATE users {{ name: text, age: number }}");
    println!("  ADD users {{ name: \"Alex\", age: 25 }}");
    println!("  FIND users WHERE age > 18 SHOW name, email");
    println!();
}
