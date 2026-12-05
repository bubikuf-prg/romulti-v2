<div align="center">

# RoMulti

**Красивый мультиаккаунт-клиент для Roblox на Windows.**
Один Roblox с одним аккаунтом — другой с другим. Всё из одного окна.

[![Build](https://github.com/bubikuf-prg/romulti-v2/actions/workflows/build.yml/badge.svg)](https://github.com/bubikuf-prg/romulti-v2/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/bubikuf-prg/romulti-v2)](https://github.com/bubikuf-prg/romulti-v2/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-blue)](https://github.com/bubikuf-prg/romulti-v2/releases)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)
[![Rust](https://img.shields.io/badge/built%20with-Rust-orange)](https://www.rust-lang.org)

</div>

---

## Что это

RoMulti — нативный десктопный клиент (Rust + [egui](https://github.com/emilk/egui), **не WebView**)
для запуска нескольких Roblox-клиентов с разными аккаунтами одновременно.

- **Темы**: тёмная, светлая, «Полночь» + 6 акцентных цветов
- **Анимации**: переходы страниц, модалок, тоглов и слайдеров
- **Звуки**: процедурные звуки интерфейса (без файлов)
- **Минимализм**: плоский дизайн, тонкие бордеры, один акцент
- **RU / EN** интерфейс
- Лёгкий exe (~15 МБ), быстрый старт, ноль зависимостей в рантайме

## Возможности

- 📂 **Аккаунты**: карточки с аватарами, Robux, присутствием («в игре»), избранным, группами и заметками
- ▶️ **Запуск в любую цель**: домой, Place ID, ссылка на игру, приватный сервер, конкретный JobId или `@игрок` (следовать за ним)
- 🔀 **Батч-запуск** с настраиваемой задержкой
- 📊 **Мониторинг клиентов**: PID, RAM и CPU каждого запущенного Roblox
- 🪟 **Выравнивание окон** плиткой по экрану
- ⚙️ **Производительность**: лимит FPS и графика (ClientSettings)
- 💤 **Anti-AFK** (опционально): пробел в окне Roblox каждые N секунд
- 🔐 **DPAPI-шифрование** кук — только ваш Windows-пользователь может их прочитать
- 📥 **Импорт** из старого Roblox Account Manager (`AccountData.json`)
- 📋 **Журнал** всех действий

## Как это работает

1. **Мульти-инстанс через мьютексы.** RobloxPlayerBeta при старте создаёт именованные
   объекты сеанса `ROBLOX_singletonMutex` и `ROBLOX_singletonEvent`. Если они уже
   существуют, клиент вместо нового окна просто фокусирует старое. RoMulti создаёт
   оба объекта **до** первого запуска Roblox и держит их всю сессию на отдельном
   потоке — поэтому каждый следующий клиент открывается отдельным окном.
   Никаких инжектов, правок файлов Roblox и закрытия чужих хэндлов.
2. **Auth-ticket на каждый запуск.** По сохранённой `.ROBLOSECURITY`-куке приложение
   запрашивает одноразовый `rbx-authentication-ticket` у `auth.roblox.com`
   (публичный CSRF-цикл, как в браузере) и запускает `RobloxPlayerBeta.exe`
   с URI `roblox-player:1+launchmode:play+gameinfo:<ticket>+placelauncherurl:<...>`.
   Каждый клиент получает свой аккаунт — без подмены кук в работающий процесс.
3. **DPAPI-хранилище.** Куки лежат в `%LOCALAPPDATA%\RoMulti\accounts.dat`,
   зашифрованные Windows DPAPI (CurrentUser). Файл нельзя прочитать на другом ПК
   или под другим пользователем. Рядом — `.bak`-бэкап на случай обрыва записи.

## Скачать

👉 **[Releases](https://github.com/bubikuf-prg/romulti-v2/releases)** — готовый `RoMulti.exe`
(собирается автоматически GitHub Actions на Windows).

> SmartScreen может предупредить при первом запуске (exe не подписан):
> **Подробнее → Выполнить в любом случае**.

## Быстрый старт

1. Скачайте `RoMulti.exe` и запустите.
2. **+ Добавить** → вставьте `.ROBLOSECURITY`-куку → **Проверить и сохранить**.
3. В поле **«Запустить в»** введите Place ID / ссылку / `@user` (или оставьте пустым для дома).
4. Нажмите **Запустить** на карточке. Повторите для других аккаунтов — окна откроются рядом.

### Как получить куку

1. Откройте `roblox.com` в окне **инкогнито** и войдите в нужный аккаунт.
2. `F12` → вкладка **Application** → **Cookies** → `https://www.roblox.com`.
3. Скопируйте значение **`.ROBLOSECURITY`**.
4. Вставьте в RoMulti и нажмите **Проверить и сохранить**.
5. Закройте окно инкогнито (**НЕ** нажимайте «Выйти» — это инвалидирует куку).

> Кука — это как пароль: кто угодно с ней может войти в аккаунт. Никому не передавайте.

## Сборка из исходников

Нужен [Rust](https://rustup.rs). На Windows:

```bat
build.bat
```

или вручную:

```bat
cargo build --release
:: exe: target\release\RoMulti.exe
```

Тесты:

```bat
cargo test
```

## Структура

```
src/
  main.rs            — точка входа
  core/
    multi_instance.rs — держатель мьютексов ROBLOX_singleton*
    launcher.rs       — запуск RobloxPlayerBeta.exe с auth-ticket
    auth.rs           — получение auth-ticket по куке
    roblox_api.rs     — API Roblox (валидация, аватары, присутствие, парсинг целей)
    vault.rs          — DPAPI-шифрование хранилища
    accounts.rs       — модель аккаунтов + импорт из RAM
    processes.rs      — трекинг процессов (CPU/RAM), окна, Anti-AFK
    clientsettings.rs — FPS/графика (ClientSettings.json)
    sound.rs          — процедурные звуки UI (rodio)
    settings.rs       — настройки
    paths.rs          — пути + поиск RobloxPlayerBeta.exe
    logger.rs         — журнал
  ui/
    app.rs            — главное окно, страницы, карточки, модалки
    theme.rs          — темы и акценты
    widgets.rs        — тоглы, слайдеры, сегменты (с анимациями)
    i18n.rs           — RU/EN
```

## Дисклеймер

RoMulti — независимый инструмент, не аффилированный с Roblox Corporation.
Мульти-инстанс официально не поддерживается Roblox и может перестать работать
после обновлений клиента. Используйте на свой риск и соблюдайте правила игр
(фарм альтами может быть запрещён в конкретных играх).

## Лицензия

[MIT](LICENSE)
