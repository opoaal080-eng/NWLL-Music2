import Foundation

func ensure(_ predicate: @autoclosure () -> Bool, _ message: String) {
    if !predicate() { fatalError(message) }
}

@main struct ArtistAttributionRegression {
    static func main() throws {
let remotelyUploaded = ArtistAttribution.resolve(
    title: "Клава Кока - Покинула чат", artist: "some_upload_account",
    source: "soundcloud", remote: true)
ensure(remotelyUploaded.artist == "Клава Кока", "must credit performer from title")
ensure(remotelyUploaded.title == "Покинула чат", "must clean artist prefix from title")
ensure(remotelyUploaded.uploader == "some_upload_account", "must preserve upload attribution")

let unnamed = ArtistAttribution.resolve(
    title: "Покинула чат", artist: "random uploader", source: "soundcloud")
ensure(unnamed.artist == "random uploader" && unnamed.attributed, "ordinary field remains available without contrary evidence")

let realMetadata = ArtistAttribution.resolve(
    title: "Песня", artist: "uploaded_by_99", source: "soundcloud",
    performer: "Настоящий артист")
ensure(realMetadata.artist == "Настоящий артист", "explicit performer wins")
let collaboration = ArtistAttribution.resolve(
    title: "Клава Кока, NILETTO — Краш", artist: "music_uploader", remote: true)
ensure(collaboration.artist == "Клава Кока, NILETTO", "collaborations should survive")
ensure(collaboration.title == "Краш", "should remove artist name from title")

let local = ArtistAttribution.resolve(title: "Песня", artist: "Исполнитель", source: "local")
ensure(local.artist == "Исполнитель", "keep local tags")

let version = ArtistAttribution.resolve(title: "Песня - Remix", artist: "someUploader", source: "soundcloud")
ensure(version.artist == "someUploader" && version.title == "Песня - Remix", "version label must not become artist")
ensure(ArtistAttribution.isRemote(source: nil, sourceURL: "https://soundcloud.com/example/track", remote: nil),
       "remote source URLs should be detected")
let reversed = ArtistAttribution.resolve(title: "Песня — Артист", artist: "Артист", source: "soundcloud")
ensure(reversed.title == "Песня" && reversed.artist == "Артист", "reverse order with artist evidence")
let swapped = ArtistAttribution.resolve(title: "Артист", artist: "Песня", source: "soundcloud", metadataArtist: "Артист")
ensure(swapped.title == "Песня" && swapped.artist == "Артист", "swapped fields corrected with metadata")
let explicit = ArtistAttribution.resolve(title: "wrong", artist: "Uploader", source: "soundcloud", metadataArtist: "Артист", metadataTitle: "Песня.mp3")
ensure(explicit.title == "Песня" && explicit.artist == "Артист", "explicit tags win")
let tight = ArtistAttribution.resolve(title: "А4–Офишлбывший.mp3", artist: "Uploader", source: "soundcloud")
ensure(tight.title == "Офишлбывший" && tight.artist == "А4", "compact dash and extension")
let bracket = ArtistAttribution.resolve(title: "Песня (Артист) (Remix).mp3", artist: "Uploader", source: "soundcloud", uploader: "Uploader")
ensure(bracket.title == "Песня (Remix)" && bracket.artist == "Артист", "bracket credit preserves version")
let titleBracket = ArtistAttribution.resolve(title: "Song (Subtitle)", artist: "Uploader", source: "soundcloud")
ensure(titleBracket.title == "Song (Subtitle)" && titleBracket.artist == "Uploader", "do not guess subtitle is artist")
let known = ArtistAttribution.resolve(title: "Spider-Man", artist: "Artist", source: "soundcloud", uploader: "Uploader")
ensure(known.title == "Spider-Man" && known.artist == "Artist", "preserve a hyphenated title and known credit")
let repeatPass = ArtistAttribution.resolve(title: tight.title, artist: tight.artist, source: "soundcloud", uploader: tight.uploader)
ensure(repeatPass.title == tight.title && repeatPass.artist == tight.artist, "normalization is stable with uploader evidence")
let artistField = ArtistAttribution.resolve(title: "Song.mp3", artist: "Real Artist", source: "soundcloud")
ensure(artistField.artist == "Real Artist" && artistField.title == "Song", "preserve ordinary artist field")
let actualUploader = ArtistAttribution.resolve(title: "Song", artist: "Real Artist", source: "soundcloud", metadataArtist: "Real Artist", uploader: "Real Artist")
ensure(actualUploader.artist == "Real Artist", "musicians can upload their own songs")
let migrated = ArtistAttribution.recoverV2(artist: ArtistAttribution.unknown, uploader: "Real Artist", version: 2)
ensure(migrated.artist == "Real Artist" && migrated.uploader == nil, "recover v2 artist")
let guests = ArtistAttribution.resolve(title: "Song ft. 6arelyhuman & kets4eki", artist: "FBM", source: "soundcloud")
ensure(guests.title == "Song" && guests.artist == "FBM, 6arelyhuman, kets4eki", "unlabelled primary must not be guessed, explicit guests are credited")
let embeddedGuests = ArtistAttribution.resolve(title: "Real Artist — Song (feat. Guest & Guest 2).mp3", artist: "FBM", source: "soundcloud")
ensure(embeddedGuests.title == "Song" && embeddedGuests.artist == "Real Artist, Guest, Guest 2" && embeddedGuests.uploader == "FBM", "embedded credit overrides uploader and retains guests")
let featVersion = ArtistAttribution.resolve(title: "Song (feat. Guest) (Remix)", artist: "Artist", source: "soundcloud")
ensure(featVersion.title == "Song (Remix)" && featVersion.artist == "Artist, Guest", "version suffix retained")
let explicitGuests = ArtistAttribution.resolve(title: "Song feat. Guest", artist: "Uploader", source: "soundcloud", metadataArtist: "Artist, Guest")
ensure(explicitGuests.title == "Song" && explicitGuests.artist == "Artist, Guest", "no duplicate guests")
let russianGuests = ArtistAttribution.resolve(title: "Песня (при уч. Гость)", artist: "Артист", source: "soundcloud")
ensure(russianGuests.title == "Песня" && russianGuests.artist == "Артист, Гость", "Russian featuring")
let artistComposite = ArtistAttribution.resolve(title: "Song", artist: "Artist — Song", source: "soundcloud")
ensure(artistComposite.title == "Song" && artistComposite.artist == "Artist", "composite artist field")
let reversedScreenshot = ArtistAttribution.resolve(title: "asteria 9D audio", artist: "FBM, 6arelyhuman, kets4eki", source: "soundcloud")
ensure(reversedScreenshot.title == "FBM (9D audio)" && reversedScreenshot.artist == "asteria, 6arelyhuman, kets4eki", "confirmed screenshot regression")
let index = ArtistAttribution.ReferenceIndex([
    .init(id: "ref1", title: "Northern Lights", artist: "Luna", isrc: nil, duration: 185, authoritative: true),
    .init(id: "ref2", title: "Moon", artist: "Luna", isrc: nil, duration: 190, authoritative: true),
    .init(id: "ref3", title: "Sky", artist: "Luna", isrc: nil, duration: 192, authoritative: true)
])
let swappedFields = index.correct(title: "Luna", artist: "Northern Lights", id: "wrong", duration: 186)
ensure(swappedFields?.title == "Northern Lights" && swappedFields?.artist == "Luna", "general reference-backed reversed fields")
let spatial = index.correct(title: "Luna 8D audio", artist: "New song, Guest", id: "wrong")
ensure(spatial?.title == "New song (8D audio)" && spatial?.artist == "Luna, Guest", "independent artist evidence")
ensure(index.correct(title: "Northern Lights", artist: "Luna", id: "correct") == nil, "correct metadata stays correct")
ensure(index.correct(title: "Unknown one", artist: "Unknown two", id: "unknown") == nil, "no guessing arbitrary reversed fields")
ensure(index.correct(title: "Luna", artist: "Northern Lights", id: "wrong", duration: 40) == nil, "different recording duration rejected")
let unicodeIndex = ArtistAttribution.ReferenceIndex([
    .init(id:"ref-unicode",title:"Ёлка １２",artist:"Луна!",isrc:"TST123",duration:180,authoritative:true)
])
let unicodeMatch = unicodeIndex.correct(title:"Луна",artist:"елка 12",id:"wrong",isrc:"TST123",duration:180)
ensure(unicodeMatch?.title == "елка 12" && unicodeMatch?.artist == "Луна", "Unicode key compatibility and ё normalization")
ensure(unicodeIndex.correct(title:String(repeating:"A",count:5000),artist:"Artist") == nil, "oversized metadata skips expensive matching")
let many = (0..<3000).map { ArtistAttribution.Reference(id:"stress-\($0)",title:"Track \($0)",artist:"Artist \($0 % 100)",isrc:nil,duration:180,authoritative:true) }
let largeIndex = ArtistAttribution.ReferenceIndex(many)
ensure(largeIndex.correct(title:"Artist 1",artist:"Track 1",id:"reversed",duration:180)?.artist == "Artist 1", "large catalogue reference matching")
print("Artist attribution regression tests passed")


    }
}
