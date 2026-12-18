# Nightwell Music для Android

Базовая версия 1.1.22-googleplay (55) из коммита f4561a9. Первая версия с Rust — 1.1.23-rust (56), пакет `fun.nightwell.music`.

## Что работает через Rust

- В `MainActivity.rankOwnedSearch` Android объединяет каталог и медиатеку, удаляет дубликаты и рассчитывает релевантность. Общее с iOS ядро `nightwell-core::top_k` выбирает 200 лучших совпадений. При одинаковой оценке сохранённые треки идут первыми, затем сохраняется исходный порядок.
- В `PlaybackService` вызов `QueueShufflePlanner.plan` передаёт номера исполнителей в Rust. Текущий трек остаётся первым. Алгоритм просматривает до 24 кандидатов и учитывает пять последних исполнителей. Генератор случайных чисел изменился, поэтому конкретная последовательность для старого seed может отличаться.
- JNI передаёт целочисленные массивы и возвращает индексы. Интерфейс, Media3, авторизация, сеть и хранилище пока остаются в Android-приложении.

## Сборка

Linux или macOS, Bash, JDK 17, Gradle 8.11.1, Android SDK 36, NDK r27d, стабильный Rust. Укажите путь к SDK в `ANDROID_HOME`. Если NDK расположен отдельно, укажите его в `ANDROID_NDK_HOME`.

Из корня репозитория выполните

```sh
sdkmanager --install 'platforms;android-36' 'build-tools;35.0.0' 'build-tools;36.0.0' 'ndk;27.3.13750724'
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
cargo test --locked --manifest-path nightwell-core/Cargo.toml
cargo test --locked --manifest-path android/rust/Cargo.toml
cd android
bash ci-gradle.sh :app:assembleDebug :app:testDebugUnitTest
```

Gradle собирает библиотеки для четырёх ABI с минимальным API 26 и выравниванием 16 КБ. JVM-тесты загружают отдельную библиотеку для компьютера. Готовый APK находится в `android/app/build/outputs/apk/debug/`.
