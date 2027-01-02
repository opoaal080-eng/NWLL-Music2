use super::*;
use crate::preferences::Slider;

impl Draw<'_> {
    pub(super) fn note(&mut self, text: &str, size: f64, lines: usize) {
        let w = self.w - 40.;
        let n = lines.max((text.chars().count() as f64 * size * 0.53 / w).ceil() as usize);
        let h = (size + 4.) * n as f64;
        self.text([20., self.y, w, h], text, size, 0., 0xffffff8c);
        self.y += h + 14.;
    }
    fn group(&mut self, icon: &'static str, title: &str) {
        self.symbol([20., self.y, 20., 28.], icon, 17., WHITE);
        self.text([48., self.y, self.w - 68., 28.], title, 17., 0.3, WHITE);
        self.y += 35.;
    }
    fn choice_row(&mut self, icon: &'static str, name: &str, info: &str, page: Page, height: f64) {
        let w = self.w;
        let y = self.y;
        let mid = y + height / 2.;
        let lines = if height > 64. { 2. } else { 1. };
        self.symbol([25., y, 34., height], icon, 21., WHITE);
        self.text(
            [76., mid - 12. - 8. * lines, w - 122., 22.],
            name,
            15.,
            0.3,
            WHITE,
        );
        self.text(
            [76., mid + 12. - 8. * lines, w - 122., 16. * lines],
            info,
            12.,
            0.,
            0xffffff8c,
        );
        self.symbol([w - 42., y, 24., height], "chevron.right", 13., DIM);
        let label = if page == Updates && self.m.db.session.update.has_update() {
            self.update_dot(54., mid - 10.);
            format!("{name}, доступна новая версия")
        } else {
            name.to_owned()
        };
        self.tap([20., y, w - 40., height], Go(page), label);
        self.y += height;
    }
    fn setting(&mut self, title: &str, on: bool, key: Setting) {
        let w = self.w;
        let h = if title.chars().count() as f64 * 8. > w - 104. {
            54.
        } else {
            44.
        };
        let y = self.y + h / 2.;
        self.text([20., self.y, w - 102., h], title, 15., 0.23, WHITE);
        self.panel(
            [w - 66., y - 13.5, 46., 27.],
            14.,
            if on { WHITE } else { 0xffffff22 },
            0,
        );
        self.panel(
            [w - if on { 44. } else { 63. }, y - 10.5, 21., 21.],
            11.,
            if on { 0x28282aff } else { 0xdadadaff },
            0,
        );
        self.tap(
            [20., self.y, w - 40., h],
            Preference(key),
            format!("{title}, {}", if on { "вкл." } else { "выкл." }),
        );
        self.y += h + 8.;
    }
    fn swipe_picker(&mut self, label: &str) {
        let w = self.w;
        let y = self.y;
        let title = "Свайп вверх\nв плеере";
        let x = 45.;
        let split = w * 0.52;
        self.symbol([18., y, 20., 46.], "arrow.up", 16., WHITE);
        self.text(
            [x, y, split - x, 46.],
            title,
            if w < 330. { 14. } else { 17. },
            0.,
            WHITE,
        );
        self.node(
            [split, y, w - split - 40., 46.],
            Item::Value(label.into(), if w < 330. { 14. } else { 17. }, 0xffffff90),
        );
        self.symbol([w - 34., y, 14., 46.], "chevron.down", 11., SOFT);
        self.tap([20., y, w - 40., 46.], Go(Swipes), title);
        self.y += 56.;
    }
    pub(super) fn adjust(&mut self, key: Slider, title: &str) {
        self.text(
            [20., self.y, self.w - 115., 26.],
            title,
            if self.w < 340. { 15. } else { 17. },
            0.,
            WHITE,
        );
        self.node([20., self.y, self.w - 40., 78.], Item::Adjust(key));
        self.y += 85.;
    }
    pub(super) fn settings(&mut self) {
        let db = self.m.db;
        let s = &db.settings;
        let w = self.w;
        self.y += 13.;
        match self.m.page {
            Menu => {
                self.symbol([25., self.y, 54., 60.], "gearshape", 36., WHITE);
                self.text(
                    [98., self.y, w - 114., 27.],
                    "Твой Nightwell",
                    if w < 315. { 19. } else { 22. },
                    0.4,
                    WHITE,
                );
                self.text(
                    [98., self.y + 29., w - 114., 41.],
                    "Оформление, звук и воспроизведение",
                    15.,
                    0.,
                    0xffffff8c,
                );
                self.y += 82.;
                self.text([20., self.y, w - 40., 22.], "Разделы", 17., 0.3, WHITE);
                self.y += 33.;
                self.choice_row(
                    "paintpalette",
                    "Темы",
                    "Стандартная, Vice Nights, Winter Edition и Terminal",
                    Themes,
                    72.,
                );
                self.choice_row(
                    "slider.horizontal.3",
                    "Кастомизация",
                    "Жесты, очередь и тексты песен",
                    Customize,
                    72.,
                );
                self.choice_row(
                    "waveform",
                    "Воспроизведение",
                    "Звук, буфер, громкость и офлайн",
                    Playback,
                    64.,
                );
                self.choice_row(
                    "arrow.down.circle",
                    "Обновления",
                    if db.session.update.has_update() { "Доступна новая версия" } else { "Проверить версию Nightwell Music" },
                    Updates,
                    60.,
                );
                self.choice_row(
                    "info.circle",
                    "О приложении",
                    "Версия и сведения о сборке",
                    About,
                    60.,
                );
                self.y += 24.;
                self.center(
                    [20., self.y, w - 40., 22.],
                    crate::preferences::VERSION,
                    11.,
                    0.,
                    DIM,
                );
                self.y += 24.;
            }
            Updates => {
                use crate::updates::State;
                self.group("arrow.down.circle", "Nightwell Music");
                self.note(crate::preferences::VERSION, 15., 1);
                let mut renewal_shown = false;
                match &db.session.update {
                    State::Idle => self.primary("Проверить обновления", CheckUpdate),
                    State::Checking(_) => self.note("Проверяем обновления…", 16., 1),
                    State::Downloading(_) => self.note("Загружаем и проверяем файл…", 16., 1),
                    State::Failed(_) => {
                        self.note("Не удалось проверить обновление.", 16., 2);
                        self.primary("Попробовать ещё раз", CheckUpdate);
                    }
                    State::Current(r) | State::Available(r) | State::Ready(r, _) => {
                        if !r.installable() {
                            self.note("На iPhone уже более новая сборка.", 16., 2);
                        } else {
                            let newer = r.newer();
                            if newer {
                                self.note(&format!("Доступна версия {} · {:.1} МБ", r.version, r.size as f64 / 1e6), 16., 1);
                            } else {
                                self.note("Установлена последняя версия.", 16., 2);
                            }
                            if !newer {
                                self.primary("Обновить подпись", RenewLocal);
                                self.note("При выборе профиля нажми «Обновить через Apple ID».", 14., 2);
                                renewal_shown = true;
                            } else if r.install_url().is_some() {
                                self.primary("Обновить через Nightwell", InstallLocal);
                            }
                            if matches!(db.session.update, State::Ready(..)) {
                                self.entry("square.and.arrow.up", "Поделиться IPA", "Файл проверен", ShareUpdate);
                            } else {
                                self.entry("arrow.down.doc", "Скачать IPA", "Проверить и сохранить отдельно", DownloadUpdate);
                            }
                        }
                        self.entry("arrow.clockwise", "Проверить ещё раз", "", CheckUpdate);
                    }
                }
                self.group("iphone", "На этом iPhone");
                if let Some(end) = &db.session.signature_expiry {
                    self.note(&format!("Подпись действует до {end}. Напомним в приложении за сутки и за два часа."), 15., 3);
                }
                self.note("Подпись выполняет сервер Nightwell. Для входа в Apple ID и установки на iPhone нужны a-Shell, Wi-Fi и Loopback.", 15., 4);
                self.entry("questionmark.circle", "Как настроить", "Без компьютера на iOS 27", SetupLocal);
                if !renewal_shown {
                    self.entry("arrow.triangle.2.circlepath", "Продлить подпись", "На сайте Nightwell с тем же Apple ID", RenewLocal);
                }
            }
            Customize => {
                self.group("rectangle.stack", "Плеер и медиатека");
                let action = SwipeUp::OPTIONS
                    .iter()
                    .find(|(v, _, _)| *v == db.swipe_up)
                    .map_or("", |(_, _, label)| *label);
                self.swipe_picker(action);
                self.note("Действие при свайпе вверх в полноэкранном плеере. Прокрутка текста песни и перемотка не меняются.",12.,3);
                for (title,state,key,description) in [
                    ("Карточки треков",s.cards,Setting::Cards,"Квадратные обложки в два столбца в избранном, плейлистах, у исполнителей и в офлайне."),
                    ("Объёмная очередь",s.depth,Setting::Depth,"Стопка обложек следующих песен. Свайпом меняй их порядок, удержанием ставь песню следующей."),
                    ("Сияние строк",s.lyric_glow,Setting::LyricGlow,"Мягкий подъём строки и подсветка каждого слова на главной, под обложкой и в тексте песни."),
                    ("Кинетический текст песен",!s.static_text,Setting::Kinetic,"Плавная подсветка слов и строк. Если точных таймкодов слов нет, движение рассчитывается по времени строки."),
                    ("Текст на главном экране",!s.hide_home,Setting::HomeLyrics,"Показывать строки песен на главной. По умолчанию включено."),
                    ("Текст под обложкой в плеере",!s.hide_inline,Setting::InlineLyrics,"Синхронизированная строка под обложкой с плавным уменьшением обложки. По умолчанию включено.")
                ]{
                    if matches!(key,Setting::LyricGlow){self.group("quote.bubble","Тексты песен")}
                    if matches!(key,Setting::Kinetic) && s.lyric_glow { continue; }
                    self.setting(title,state,key);
                    self.note(description,12.,2);
                }
            }
            Playback => {
                self.group("waveform", "Звук");
                self.setting("Пространственное аудио", s.spatial_audio, Setting::SpatialAudio);
                self.note("Расширяет стереосцену в наушниках и на динамиках. Работает для всех треков.", 12., 2);
                self.setting(
                    "Исключать Explicit из рекомендаций",
                    s.clean,
                    Setting::Clean,
                );
                self.note("Не влияет на избранное, плейлисты и ручной поиск.", 12., 1);
                self.choice_row(
                    "slider.vertical.3",
                    "Общий эквалайзер",
                    "Настройки звука для всех треков",
                    Equalizer,
                    58.,
                );
                self.y += 12.;
                self.group("arrow.down.to.line", "Поток и офлайн");
                self.setting(
                    "Играть текущий трек до готовности следующего",
                    s.seamless,
                    Setting::Seamless,
                );
                self.note("При переключении название, исполнитель и обложка меняются сразу. Пока новый трек готовится, предыдущий продолжает звучать. Если выключить, переключение прервёт его сразу.",12.,4);
                self.setting(
                    "Автоматически скачивать избранное",
                    s.auto_download,
                    Setting::AutoDownload,
                );
                self.note("Новые избранные треки сохраняются для офлайна.", 12., 1);
                self.group("slider.horizontal.3", "Параметры воспроизведения");
                self.adjust(Slider::Fade, "Переход между треками");
                self.note("Плавное затухание и нарастание громкости.", 12., 1);
                self.adjust(Slider::Buffer, "Буфер потока");
                self.note("Меньше буфер: быстрее старт, но выше риск пауз на слабой сети. При обрывах выбери 8 или 12 секунд.",12.,3);
                self.adjust(Slider::Level, "Одинаковая громкость");
                self.note("Мягко уменьшает громкость более громких треков. На Bluetooth выравнивание становится доступно после анализа записи.",12.,3);
                self.note(
                    &format!(
                        "Диагностика: {} · API: {} · Аудио: {}",
                        db.session.transport.as_deref().unwrap_or("Nightwell"),
                        if self.m.connected {
                            "доступен"
                        } else {
                            "нет связи"
                        },
                        if self.m.playing {
                            "играет"
                        } else {
                            "пауза"
                        }
                    ),
                    12.,
                    2,
                );
                if let Some(message) = &db.session.last_stream_failure {
                    self.note(
                        &format!("Последний сбой\n{message}"),
                        12.,
                        1 + message.lines().count(),
                    );
                }
            }
            _ => {
                self.text(
                    [20., self.y, w - 40., 30.],
                    "Nightwell Music",
                    17.,
                    0.3,
                    WHITE,
                );
                self.y += 36.;
                self.text(
                    [20., self.y, w - 40., 22.],
                    crate::preferences::VERSION,
                    13.,
                    0.22,
                    SOFT,
                );
                self.y += 30.;
            }
        }
    }
    pub(super) fn themes(&mut self) {
        let w = self.w;
        self.y += 8.;
        self.note(
            "Выбери оформление. Тема сохраняется и применяется сразу.",
            15.,
            2,
        );
        let width = (w - 54.) / 2.;
        let h = width.min(180.) * 0.87;
        for (i, (theme, detail)) in [
            (Theme::Standard, "Чёрно-белый Nightwell"),
            (Theme::Vice, "Неон и закат в стиле GTA VI"),
            (Theme::Winter, "Зимняя ночь и шампанское золото"),
            (Theme::Terminal, "Код, двоичные потоки и настраиваемый неон"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 20. + (width + 14.) * (i % 2) as f64;
            let y = self.y;
            let selected = self.m.db.theme == theme;
            self.node([x, y, width, h], Item::ThemeArt(theme, selected));
            self.text(
                [x, y + h + 5., width - if selected { 18. } else { 0. }, 23.],
                theme.name(),
                if width < 138. { 13. } else { 15. },
                0.3,
                WHITE,
            );
            if selected {
                self.symbol(
                    [x + width - 19., y + h + 5., 19., 23.],
                    "checkmark.circle.fill",
                    16.,
                    WHITE,
                )
            }
            self.text(
                [x, y + h + 30., width, if width < 135. { 48. } else { 34. }],
                detail,
                12.,
                0.,
                0xffffff8c,
            );
            let block = h + if width < 135. { 90. } else { 78. };
            self.tap([x, y, width, block - 6.], ThemeChoice(theme), theme.name());
            if i % 2 == 1 {
                self.y += block;
            }
        }
        self.note("Выбранная тема не влияет на качество звука.", 11., 1)
    }
}
