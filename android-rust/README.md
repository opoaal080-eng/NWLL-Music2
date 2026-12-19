# Nightwell Music для Android

Код приложения и генератор системных классов написаны на Rust. Общие модули находятся в `../ios-rust/src` и `../nightwell-core/src`. Android использует Rust-библиотеки из этих каталогов и значок приложения.

## Сборка

Нужны Rust, Android SDK 36, Build Tools 36.0.0, NDK 27.3.13750724, JDK 17 для инструментов Android, zip и Python 3 для проверки APK. Укажи каталог SDK в `ANDROID_HOME`. Если NDK расположен вне SDK, задай `ANDROID_NDK_HOME`.

Из каталога `android-rust` выполни

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo test --locked
bash build.sh
```

Результат — `target/Nightwell.apk` для ARM64 и x86_64. Сборка создаёт отладочный ключ в `target/debug.keystore`. Для установки обновлений используй тот же ключ. Указать путь к существующему отладочному ключу можно в `ANDROID_DEBUG_KEYSTORE`.

## Системные классы

Android создаёт компоненты по имени. Генератор `tools/host.rs` создаёт временные классы для NativeActivity, MediaSession, службы воспроизведения, наблюдателя MediaPlayer и двух виджетов. D8 из Android SDK преобразует их в `classes.dex`. Исходники Java и Kotlin, компиляция через javac и готовый DEX для сборки не нужны.

Имена классов должны совпадать с `AndroidManifest.xml`, а сигнатуры вызовов JNI — с обработчиками в `src/android/media.rs` и `src/android/mix.rs`. При изменении имён проверь также подключение существующих виджетов при обновлении приложения.
