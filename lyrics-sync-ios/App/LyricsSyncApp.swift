import SwiftUI
import AVFoundation
import UniformTypeIdentifiers
import WhisperKit
import UIKit

private let accent = Color(red:0.72,green:0.63,blue:1)
private let surface = Color(red:0.105,green:0.105,blue:0.15)

@main struct LyricsSyncApp: App {
    var body: some Scene { WindowGroup { MainView().preferredColorScheme(.dark) } }
}
struct SavedProject: Codable {
    var audio: String
    var vocals: String?
    var lyrics: String
    var language: String
    var model: String
    var words: [TimedWord]
}
@MainActor final class Studio: ObservableObject {
    @Published var lyrics = ""
    @Published var language = "ru"
    @Published var model = "large-v3-v20240930_626MB"
    @Published var words: [TimedWord] = []
    @Published var audioName = ""
    @Published var vocalName: String?
    @Published var status = "Импортируй трек и вставь текст."
    @Published var busy = false
    @Published var importingAudio = false
    @Published var importError: String?
    @Published var playing = false
    @Published var position = 0.0
    @Published var duration = 0.0
    @Published var exported: URL?
    @Published var onlyMissing = false
    @Published var selection: UUID?
    private var player: AVAudioPlayer?
    private var operation: Task<Void,Never>?
    private var timer: Timer?
    private let folder: URL
    private var audioURL: URL?
    private var vocalURL: URL?
    init() {
        folder = FileManager.default.urls(for:.applicationSupportDirectory,in:.userDomainMask)[0].appendingPathComponent("LyricsSync",isDirectory:true)
        try? FileManager.default.createDirectory(at:folder,withIntermediateDirectories:true)
        var f = folder
        var values = URLResourceValues(); values.isExcludedFromBackup = true
        try? f.setResourceValues(values)
        timer = Timer.scheduledTimer(withTimeInterval:0.05,repeats:true) { [weak self] _ in
            Task { @MainActor in
                guard let self, let player = self.player else { return }
                self.position = player.currentTime; self.playing = player.isPlaying
            }
        }
        restore()
    }
    func save() {
        do {
            let p = SavedProject(audio:audioURL?.lastPathComponent ?? "",vocals:vocalURL?.lastPathComponent,lyrics:lyrics,language:language,model:model,words:words)
            try JSONEncoder().encode(p).write(to:folder.appendingPathComponent("project.json"),options:.atomic)
        } catch { status = "Не удалось сохранить проект: \(error.localizedDescription)" }
    }
    private func restore() {
        guard let data = try? Data(contentsOf:folder.appendingPathComponent("project.json")),let p = try? JSONDecoder().decode(SavedProject.self,from:data) else { return }
        lyrics = p.lyrics; language = p.language; model = p.model; words = p.words
        if let v = p.vocals { let u = folder.appendingPathComponent(v); if FileManager.default.fileExists(atPath:u.path) { vocalURL = u; vocalName = u.lastPathComponent } }
        if !p.audio.isEmpty { let u = folder.appendingPathComponent(p.audio); do { try loadPlayer(u); status = "Проект восстановлен." } catch { status = error.localizedDescription } }
    }
    private func loadPlayer(_ url: URL) throws {
        let newPlayer = try AVAudioPlayer(contentsOf:url)
        guard newPlayer.duration > 0 else { throw SyncError.message("Пустая аудиозапись.") }
        try AVAudioSession.sharedInstance().setCategory(.playback,mode:.default)
        player?.stop(); player = newPlayer; newPlayer.prepareToPlay()
        audioURL = url; audioName = url.lastPathComponent; duration = newPlayer.duration; position = 0; playing = false
    }
    func importAudio(_ source: URL, vocals: Bool) {
        guard !busy, !importingAudio else { return }
        importingAudio = true
        importError = nil
        status = "Импорт аудио… Если файл в облаке, сначала он будет скачан."
        let destinationFolder = folder
        Task<Void, Never> { [weak self] in
            guard let self else { return }
            defer { self.importingAudio = false }
            var imported: URL?
            do {
                let worker = Task.detached(priority: .userInitiated) {
                    try AudioImport.copyAndPrepare(source, to: destinationFolder)
                }
                let destination = try await worker.value
                imported = destination
                if vocals {
                    let check = try AVAudioPlayer(contentsOf: destination)
                    guard self.duration > 0, abs(check.duration - self.duration) <= 1 else {
                        throw SyncError.message("Вокальная дорожка должна иметь ту же длительность и начало, что и трек.")
                    }
                    if let old = self.vocalURL { try? FileManager.default.removeItem(at: old) }
                    self.vocalURL = destination
                    self.vocalName = source.lastPathComponent
                    self.status = "Вокальная дорожка подключена."
                } else {
                    let old = self.audioURL
                    try self.loadPlayer(destination)
                    if let old { try? FileManager.default.removeItem(at: old) }
                    if let v = self.vocalURL { try? FileManager.default.removeItem(at: v) }
                    self.vocalURL = nil
                    self.vocalName = nil
                    self.words = []
                    self.audioName = source.lastPathComponent
                    self.status = "Трек загружен: \(source.lastPathComponent)"
                }
                self.exported = nil
                self.save()
            } catch {
                if let imported { try? FileManager.default.removeItem(at: imported) }
                let message = "\(source.lastPathComponent)\n\(error.localizedDescription)"
                self.status = "Ошибка импорта: \(error.localizedDescription)"
                self.importError = message
            }
        }
    }
    func toggle() {
        guard let player else { return }
        if player.isPlaying { player.pause() } else { player.play() }
        playing = player.isPlaying
    }
    func seek(_ t: Double) {
        let p = min(max(0,t),duration); player?.currentTime = p; position = p
    }
    func createManual() {
        words = LyricsEngine.tokens(lyrics); exported = nil
        status = "Выбери слово и нажми «Начало = позиция»."; save()
    }
    func synchronize() {
        guard !busy, !importingAudio, let file = vocalURL ?? audioURL else { return }
        let source = LyricsEngine.tokens(lyrics)
        guard source.count <= 3000 else { status = "Текст слишком длинный."; return }
        player?.pause(); playing = false; busy = true; exported = nil
        let lang = language, chosen = model
        status = "Загрузка модели Core ML. При первом запуске нужен интернет."
        operation = Task<Void, Never> { [weak self] in
            guard let self else { return }
            await self.runSync(file: file, source: source, lang: lang, chosen: chosen)
        }
    }

    private func runSync(file: URL, source: [TimedWord], lang: String, chosen: String) async {
        defer { busy = false; operation = nil }
        do {
            let config = WhisperKitConfig(model: chosen, verbose: false)
            let pipe = try await WhisperKit(config)
            try Task<Never, Never>.checkCancellation()
            status = "Распознавание вокала на устройстве…"
            let options = DecodingOptions(language: lang, wordTimestamps: true, concurrentWorkerCount: 1)
            let result: [TranscriptionResult] = try await pipe.transcribe(audioPath: file.path, decodeOptions: options)
            try Task<Never, Never>.checkCancellation()
            var segments: [TranscriptionSegment] = []
            for item in result { segments.append(contentsOf: item.segments) }
            var recognized: [HeardWord] = []
            var generated: [TimedWord] = []
            var generatedLines: [String] = []
            for (row, segment) in segments.enumerated() {
                var line: [String] = []
                let timings: [WordTiming] = segment.words ?? []
                for w in timings {
                    let cleaned = w.word.trimmingCharacters(in: CharacterSet.whitespacesAndNewlines)
                    if cleaned.isEmpty { continue }
                    let start = Double(w.start)
                    let end = Double(w.end)
                    let confidence = Double(w.probability)
                    guard start.isFinite, end.isFinite, start >= 0, end >= start else { continue }
                    let heard = HeardWord(text: cleaned, start: start, end: end, confidence: confidence)
                    recognized.append(heard)
                    if source.isEmpty {
                        let word = TimedWord(line: row, text: cleaned, start: start, end: end, confidence: confidence)
                        generated.append(word)
                        line.append(cleaned)
                    }
                }
                if !line.isEmpty { generatedLines.append(line.joined(separator: " ")) }
            }
            recognized.sort { $0.start < $1.start }
            guard !recognized.isEmpty else { throw SyncError.message("Модель не нашла слов. Попробуй отдельную вокальную дорожку.") }
            if source.isEmpty {
                words = generated
                lyrics = generatedLines.joined(separator: "\n")
            } else {
                status = "Сопоставление введённого текста с распознанными словами…"
                let heard = recognized
                let worker = Task.detached(priority: .userInitiated) { () throws -> [TimedWord] in
                    try LyricsEngine.align(source, heard)
                }
                let aligned = try await withTaskCancellationHandler(operation: {
                    try await worker.value
                }, onCancel: { worker.cancel() })
                try Task<Never, Never>.checkCancellation()
                words = aligned
            }
            let missing = words.filter { $0.start == nil }.count
            status = "Готово: \(words.count-missing) из \(words.count) слов. Проверь тайминги на слух."
            save()
        } catch is CancellationError {
            status = "Обработка отменена."
        } catch {
            status = "Ошибка: \(error.localizedDescription)"
        }
    }
    func cancel() { operation?.cancel(); status = "Отмена обработки…" }
    func mark(_ id: UUID, end: Bool) {
        guard let index = words.firstIndex(where:{$0.id==id}) else { return }
        if end { words[index].end = position } else { words[index].start = position; if let e=words[index].end,e<position { words[index].end=nil } }
        exported=nil; save()
    }
    func setTime(_ id: UUID, start: Double?, end: Double?) {
        guard let index = words.firstIndex(where:{$0.id==id}) else { return }
        words[index].start=start; words[index].end=end; exported=nil; save()
    }
    func export(copy: Bool) {
        do {
            guard words.map(\.text) == LyricsEngine.tokens(lyrics).map(\.text) else { throw SyncError.message("Текст изменился. Повтори синхронизацию.") }
            let output = try LyricsEngine.export(words,duration:duration)
            let url = folder.appendingPathComponent("Nightwell-Lyrics.lrc")
            try output.write(to:url,atomically:true,encoding:.utf8)
            exported = url
            if copy { UIPasteboard.general.string=output }
            status = copy ? "Enhanced LRC скопирован." : "Enhanced LRC готов."
        } catch { status = error.localizedDescription }
    }
}
struct MainView: View {
    @StateObject private var s=Studio()
    @State private var importing=false
    @State private var vocals=false
    @State private var selectedTab=0
    @State private var editWord: TimedWord?
    @State private var editStart=""
    @State private var editEnd=""
    @Environment(\.scenePhase) private var phase
    var body: some View {
        VStack(spacing:0) {
            HStack {
                VStack(alignment:.leading,spacing:4) {
                    Text("NIGHTWELL STUDIO").font(.system(size:10,weight:.heavy,design:.monospaced)).tracking(3).foregroundStyle(accent)
                    Text("Lyrics Sync").font(.system(size:30,weight:.bold,design:.rounded))
                }
                Spacer()
                Text("0.2").font(.caption.monospaced()).foregroundStyle(.secondary)
            }.padding(20)
            HStack(spacing:8) { tab("Проект",0,"waveform"); tab("Тайминги",1,"list.bullet"); tab("Просмотр",2,"music.note") }.padding(.horizontal,16)
            ScrollView {
                VStack(alignment:.leading,spacing:14) {
                    if selectedTab==0 { setup }
                    if selectedTab==1 { timings }
                    if selectedTab==2 { preview }
                }.padding(16)
            }
            transport.padding(16)
        }.background(Color(red:0.045,green:0.045,blue:0.075).ignoresSafeArea())
        .sheet(isPresented: $importing) {
            AudioDocumentPicker { url in
                let isVocal = vocals
                importing = false
                if let url { s.importAudio(url, vocals: isVocal) }
            }
            .ignoresSafeArea()
        }
        .onOpenURL { url in
            if url.isFileURL {
                selectedTab = 0
                s.importAudio(url, vocals: false)
            }
        }
        .alert("Не удалось импортировать", isPresented: Binding(
            get: { s.importError != nil },
            set: { if !$0 { s.importError = nil } }
        )) {
            Button("OK", role: .cancel) { s.importError = nil }
        } message: {
            Text(s.importError ?? "")
        }
        .onChange(of:phase) { _, value in if value != .active { s.save() } }
        .sheet(item:$editWord) { w in
            VStack(alignment:.leading,spacing:16) {
                Text(w.text).font(.largeTitle.bold())
                Text("Начало, секунды"); TextField("0.000",text:$editStart).keyboardType(.decimalPad).padding().background(surface,in:RoundedRectangle(cornerRadius:12))
                Text("Конец, секунды"); TextField("0.000",text:$editEnd).keyboardType(.decimalPad).padding().background(surface,in:RoundedRectangle(cornerRadius:12))
                action("Сохранить","checkmark") {
                    let a=Double(editStart.replacingOccurrences(of:",",with:"."))
                    let b=Double(editEnd.replacingOccurrences(of:",",with:"."))
                    guard editStart.isEmpty || a.map({$0.isFinite && $0>=0 && $0<s.duration})==true,
                          editEnd.isEmpty || b.map({$0.isFinite && $0>=0 && $0<=s.duration})==true else { s.status="Неверный таймкод."; return }
                    s.setTime(w.id,start:a,end:b); editWord=nil
                }
                action("Закрыть","xmark") { editWord=nil }
                Spacer()
            }.padding(24).presentationDetents([.medium,.large])
        }
    }
    func tab(_ label:String,_ index:Int,_ icon:String)->some View {
        Button { selectedTab=index } label: {
            VStack(spacing:5) { Image(systemName:icon); Text(label).font(.caption.bold()) }.frame(maxWidth:.infinity).padding(.vertical,12)
                .foregroundStyle(selectedTab==index ? accent : Color.secondary)
                .background(selectedTab==index ? surface : Color.clear,in:RoundedRectangle(cornerRadius:14))
        }.buttonStyle(.plain)
    }
    func action(_ label:String,_ icon:String,disabled:Bool=false,_ run:@escaping ()->Void)->some View {
        Button(action:run) { Label(label,systemImage:icon).font(.subheadline.bold()).frame(maxWidth:.infinity,alignment:.leading).padding(14).foregroundStyle(accent).background(surface,in:RoundedRectangle(cornerRadius:14)) }.buttonStyle(.plain).disabled(disabled).opacity(disabled ? 0.4 : 1)
    }
    var setup: some View {
        VStack(alignment:.leading,spacing:12) {
            Text("01  /  АУДИО").font(.caption.bold()).foregroundStyle(accent)
            action(s.audioName.isEmpty ? "Выбрать аудиофайл" : s.audioName,"music.note",disabled:s.busy || s.importingAudio){ vocals=false;importing=true }
            action(s.vocalName == nil ? "Добавить отдельный вокал (необязательно)" : "Вокал: "+(s.vocalName ?? ""),"waveform",disabled:s.busy || s.importingAudio || s.duration<=0){ vocals=true;importing=true }
            Text("Вокал должен быть синхронен с оригиналом. Автоматическое разделение дорожек пока не включено.").font(.caption).foregroundStyle(.secondary)
            Text("02  /  ТЕКСТ").font(.caption.bold()).foregroundStyle(accent)
            TextEditor(text:$s.lyrics).font(.body).scrollContentBackground(.hidden).frame(minHeight:200).padding(8).background(surface,in:RoundedRectangle(cornerRadius:14)).disabled(s.busy)
            Text("Можно оставить поле пустым для распознавания. Готовый текст повышает управляемость результата.").font(.caption).foregroundStyle(.secondary)
            Picker("Язык",selection:$s.language){ Text("Русский").tag("ru");Text("English").tag("en") }.pickerStyle(.segmented).disabled(s.busy)
            Picker("Модель",selection:$s.model){ Text("Large v3 Turbo").tag("large-v3-v20240930_626MB");Text("Medium").tag("medium");Text("Small").tag("small") }.tint(accent).disabled(s.busy)
            action("Синхронизировать","sparkles",disabled:s.busy || s.importingAudio || s.duration<=0){s.synchronize();selectedTab=1}
            action("Ручная разметка","pencil",disabled:s.busy || s.lyrics.trimmingCharacters(in:.whitespacesAndNewlines).isEmpty){s.createManual();selectedTab=1}
            action("Сохранить проект","square.and.arrow.down"){s.save()}
        }
    }
    var timings: some View {
        VStack(alignment:.leading,spacing:10) {
            Text("\(s.words.count) слов · без времени: \(s.words.filter{$0.start==nil}.count)").font(.headline)
            Toggle("Только пропущенные",isOn:$s.onlyMissing).tint(accent)
            LazyVStack(spacing:6) {
                ForEach(s.words.filter{ !s.onlyMissing || $0.start==nil }) { w in
                    HStack {
                        Button { s.selection=w.id; if let p=w.start {s.seek(p)} } label: {
                            VStack(alignment:.leading) {
                                Text(w.text).font(.body.bold()).foregroundStyle(w.start==nil ? .orange : .white)
                                Text(w.start.map{String(format:"%.3f с",$0)} ?? "нет времени").font(.caption.monospaced()).foregroundStyle(.secondary)
                            }.frame(maxWidth:.infinity,alignment:.leading)
                        }.buttonStyle(.plain)
                        Button {s.mark(w.id,end:false)} label:{Image(systemName:"clock.badge.checkmark").padding(8)}.buttonStyle(.plain).foregroundStyle(accent)
                        Button {editStart=w.start.map{String(format:"%.3f",$0)} ?? "";editEnd=w.end.map{String(format:"%.3f",$0)} ?? "";editWord=w} label:{Image(systemName:"pencil").padding(8)}.buttonStyle(.plain)
                    }.padding(12).background(s.selection==w.id ? accent.opacity(0.18):surface,in:RoundedRectangle(cornerRadius:12)).disabled(s.busy)
                }
            }
        }
    }
    var preview: some View {
        VStack(alignment:.leading,spacing:18) {
            let rows=Dictionary(grouping:s.words,by:\.line).sorted{$0.key<$1.key}
            ForEach(rows,id:\.key) { row in
                let line=row.value.reduce(Text("")) { acc,w in
                    acc+Text(w.text+" ").foregroundColor(w.start.map{$0<=s.position}==true ? .white : .white.opacity(0.32))
                }
                line.font(.system(size:26,weight:.bold,design:.rounded)).onTapGesture{if let t=row.value.first?.start{s.seek(t)}}
            }
            action("Копировать Enhanced LRC","doc.on.doc",disabled:s.busy || s.words.isEmpty){s.export(copy:true)}
            action("Подготовить файл LRC","arrow.down.doc",disabled:s.busy || s.words.isEmpty){s.export(copy:false)}
            if let url=s.exported { ShareLink(item:url){Label("Поделиться LRC",systemImage:"square.and.arrow.up").padding(12)}.tint(accent) }
        }
    }
    var transport: some View {
        VStack(alignment:.leading,spacing:8) {
            if s.importingAudio { HStack { ProgressView().tint(accent); Text("Импорт аудио").font(.caption) } }
            if s.busy { HStack{ProgressView().tint(accent);Spacer();Button("Отменить"){s.cancel()}.tint(accent)} }
            Text(s.status).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
            Slider(value:Binding(get:{s.position},set:{s.seek($0)}),in:0...max(0.01,s.duration)).tint(accent).disabled(s.duration<=0)
            HStack {
                Text(String(format:"%.2f",s.position)).font(.caption.monospacedDigit())
                Spacer()
                Button{s.toggle()}label:{Image(systemName:s.playing ? "pause.fill":"play.fill").font(.title2).frame(width:48,height:40)}.tint(.white).disabled(s.duration<=0)
                Spacer()
                Text(String(format:"%.2f",s.duration)).font(.caption.monospacedDigit())
            }
        }.padding(14).background(surface,in:RoundedRectangle(cornerRadius:18))
    }
}
