#ifndef NIGHTWELL_CORE_H
#define NIGHTWELL_CORE_H
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct NWSearchRank {
    int64_t score;
    int64_t provider;
    uint64_t owned;
    uint64_t offset;
} NWSearchRank;

uint32_t nw_core_abi_version(void);
/* Reorders the caller-owned array. Returns the length of its sorted best prefix.
 * The pointer must be aligned and valid for count writable entries for the call.
 * No pointer is retained. The suffix has unspecified ordering. */
size_t nw_search_top_k(NWSearchRank *rows, size_t count, size_t limit);

/* Rust client native streaming policy; output is a borrowed UTF-8 byte buffer. */
size_t nw_audio_stream_path(const uint8_t *id, size_t id_len,
    const uint8_t *source, size_t source_len, uint32_t quality,
    bool available, bool quality_requested, uint8_t *output, size_t capacity);
double nw_audio_buffer_seconds(double seconds);
/* iOS only. Return an owned AVURLAsset (+1) to be released by the caller. */
void *nw_audio_create_asset(void *url, void *cookies);

typedef struct NWQueueRow {
    uint64_t id;
    uint64_t manual;
    size_t offset;
} NWQueueRow;
typedef struct NWRecommendationRow {
    uint64_t id, recording, performer, provider;
    size_t rank;
    uint64_t excluded, recent;
    double taste;
} NWRecommendationRow;
size_t nw_queue_insert(const NWQueueRow *rows, size_t count, size_t current, uint64_t requested, bool next, size_t limit, NWQueueRow *output, size_t capacity, size_t *new_index);
size_t nw_queue_remove(const NWQueueRow *rows, size_t count, size_t current, const uint64_t *removed, size_t removed_count, NWQueueRow *output, size_t capacity);
size_t nw_queue_next_manual(const NWQueueRow *rows, size_t count, size_t current);
size_t nw_collection_edit(uint32_t op, const uint64_t *a, size_t na, const uint64_t *b, size_t nb, const uint64_t *c, size_t nc, uint64_t x, uint64_t y, bool front, uint64_t *output, size_t capacity);
size_t nw_recommendation_order(const NWRecommendationRow *rows, size_t count, size_t *output, size_t capacity);
double nw_taste_increment(double seconds, bool skipped);
double nw_taste_weight(double old, double increment);
double nw_offline_delay(int64_t attempt, double retry_after, bool preparing);
bool nw_http_transient(int64_t status);
bool nw_network_transient(int64_t code, bool playback);
bool nw_should_retry(bool read_only, int64_t attempt, bool transient);

/* PCM filter instances are owned by one serialized audio callback. */
void *nw_eq_new(void);
void nw_eq_free(void *instance);
void nw_eq_prepare(void *instance, const double *values, size_t count, double rate, size_t channels);
bool nw_eq_active(void *instance);
double nw_eq_sample(void *instance, double input, size_t channel);
void *nw_room_new(void);
void nw_room_free(void *instance);
void nw_room_configure(void *instance, double rate, size_t channels);
void nw_room_wet(void *instance, float wet);
bool nw_room_active(void *instance);
double nw_room_sample(void *instance, double input, size_t channel);

/* Existing SQLite snapshot format (Apple platform system SQLite). */
uint8_t *nw_cache_read(const char *path, const char *key, size_t limit, size_t *length);
void nw_cache_free(uint8_t *data, size_t length);
bool nw_cache_write(const char *path, const char *key, const uint8_t *data, size_t length, size_t limit, size_t entries, size_t total, double now);
bool nw_cache_remove(const char *path, const char *key);
double nw_transfer_predict(const double *features, size_t count);
typedef struct NWRhythmRow {
    uint64_t id, recording, artist, provider;
    size_t offset;
    bool excluded, same_artist, same_album;
    size_t overlap;
    double taste;
} NWRhythmRow;
size_t nw_rhythm_rank(const NWRhythmRow *rows, size_t count, size_t limit, size_t *out, size_t capacity);
int64_t nw_skip_next(int64_t count, double previous, double now, bool exists);
bool nw_skip_blocked(int64_t count, double previous, double now);

typedef struct NWListeningRow {
    uint64_t track, id;
    double day, latest, seconds;
    int64_t plays;
    size_t offset;
} NWListeningRow;
size_t nw_listening_rank(const NWListeningRow *rows, size_t count, double start, bool has_start, double now, NWListeningRow *out, size_t capacity);
bool nw_moment_valid(double start, double end);

double nw_text_compare(uint32_t mode, const uint64_t *a, size_t na, const uint64_t *b, size_t nb);
bool nw_search_complete_words(const char *query, const char *fields);
int64_t nw_search_score(bool core, bool layout, bool artist, bool all_words, bool prefix, bool contains, bool translit, bool version, bool detail);
bool nw_lyrics_validate(const double *times, size_t n, double start, double end);
int64_t nw_lyrics_active(const double *times, size_t n, double position);
int64_t nw_lyrics_estimated(const double *weights, size_t n, double start, double end, double position);

/* Native NSURLRequest creation. Returned object is retained (+1). */
void *nw_api_make_request(void *url, const char *method, const char *path, bool query,
    void *device, void *token, void *csrf, void *body, double timeout, bool has_timeout);
bool nw_api_success(int64_t status);
bool nw_download_http_retry(int64_t status);
size_t nw_sync_merge(const uint64_t *ids, size_t count, size_t old, const uint64_t *removed, size_t removed_count, size_t *out, size_t capacity);
typedef struct NWDownloadRow {
    uint64_t key;
    double retry_at;
    int64_t attempts, order;
    size_t offset;
} NWDownloadRow;
size_t nw_download_plan(const NWDownloadRow *rows, size_t count, size_t active, size_t parallel, double now, size_t *out, size_t capacity);

void *nw_nwz_open(const char *path, size_t *length);
void nw_nwz_close(void *reader);
bool nw_nwz_range(void *reader, size_t offset, size_t count, uint8_t *out);
bool nw_together_code(const uint8_t *bytes, size_t count);
double nw_together_position(double position, double server, double updated, bool playing);
bool nw_together_seek(double local, double expected);
double nw_sleep_duration(int64_t minutes);
int64_t nw_sleep_remaining(double seconds);

/* Offline PCM analysis. The decoder owns the sample buffers during feed. */
void *nw_envelope_create(double rate);
void nw_envelope_destroy(void *core);
bool nw_envelope_feed(void *core, const float * const *planes, size_t channels, size_t frames);
size_t nw_envelope_finish(void *core, float *out, size_t capacity, double *fps, float *rms);
double nw_envelope_level(const float *values, size_t n, double fps, double duration, double seconds, bool playing);
bool nw_artwork_palette(const uint8_t *pixels, size_t count, size_t width, size_t height, double *out, size_t capacity);

typedef struct NWShuffleRow { uint64_t id; size_t offset; bool same_artist, recent_artist; double noise; } NWShuffleRow;
size_t nw_smart_shuffle(const NWShuffleRow *rows, size_t count, const uint64_t *recent, size_t history);
typedef struct NWArtistEvidenceRow { uint64_t id, isrc; double duration; bool authoritative; } NWArtistEvidenceRow;
int64_t nw_artist_evidence(const NWArtistEvidenceRow *rows, size_t count, uint64_t code, double duration);
bool nw_artist_should_swap(int64_t forward, int64_t reverse, bool confirmed, bool artist_evidence);
bool nw_payment_confirmed(bool same_account, bool premium, double expiry, double previous, double now);
typedef struct NWMeterSnapshot { double level, rms, voice, bass, mid, treble; } NWMeterSnapshot;
void *nw_meter_create(void);
void nw_meter_destroy(void *core);
void nw_meter_configure(void *core, double rate);
bool nw_meter_frame(void *core, double mono, double power, NWMeterSnapshot *out);

void *nw_player_state_new(int64_t saved);
void nw_player_state_free(void *state);
int64_t nw_player_state_get(void *state, uint32_t field);
void nw_player_state_set(void *state, uint32_t field, int64_t value);
int64_t nw_player_forward(void *state, size_t count, bool wave);
int64_t nw_player_finish(void *state, size_t count, bool wave, bool same_repeat, bool resume);
bool nw_player_restart_previous(int64_t direction, bool restart, bool repeated, double position);
int64_t nw_player_step_index(int64_t index, int64_t step, int64_t count);
void *nw_live_new(double last_write);
void nw_live_free(void *state);
int64_t nw_live_revision(void *state);
void nw_live_set_revision(void *state, int64_t revision);
bool nw_live_flag(void *state, uint32_t field);
void nw_live_set_flag(void *state, uint32_t field, bool value);
double nw_live_last_write(void *state);
void nw_live_set_last_write(void *state, double value);
bool nw_live_should_publish(void *state, bool active, double now);
uint32_t nw_live_accept(void *state, int64_t revision, bool mine, bool has_track, bool playing);
double nw_live_position(double raw);
int64_t nw_auth_result(bool challenge, bool user);
void nw_sound_sanitize(double *values, size_t count);
int64_t nw_audio_container(const uint8_t *data, size_t n);
bool nw_artwork_response(int64_t status, size_t count, const char *mime);

void *nw_transfer_index_new(void);
void nw_transfer_index_free(void *index);
void nw_transfer_index_id(void *index, size_t offset, const char *id);
void nw_transfer_index_add(void *index, uint32_t kind, const char *value, size_t offset);
void nw_transfer_query_reset(void *index);
void nw_transfer_query_vote(void *index, uint32_t kind, const char *value, double base);
size_t nw_transfer_query_exact(void *index, size_t *out, size_t capacity);
size_t nw_transfer_query_rank(void *index, size_t count, size_t *out, size_t capacity);
int64_t nw_transfer_accept(uint32_t mode, const double *features, size_t n, double probability, double *score);
size_t nw_playlist_cache_evict(const size_t *sizes, size_t count, size_t max_entries, size_t max_tracks);
bool nw_safe_id(const char *id, size_t limit);
bool nw_offline_size(int64_t bytes, int64_t expected, bool has_expected);

/* Actor-owned authentication state; borrowed string valid until mutation. */
void *nw_auth_new(void);
void nw_auth_free(void *state);
const char *nw_auth_string(void *state, uint32_t field);
void nw_auth_set(void *state, uint32_t field, const char *value);
void nw_auth_clear_device(void *state);
bool nw_auth_bind(void *state, const char *owner);
bool nw_catalog_needs_sync(int64_t revision, int64_t cursor);
uint32_t nw_catalog_page(bool reset, int64_t old_alias, int64_t new_alias);
bool nw_catalog_refresh_lyrics(bool current, int64_t revision, int64_t old);
bool nw_catalog_visibility_due(bool force, double now, double last);
bool nw_checkpoint_accept(double position, double latest, double saved, double now);

void *nw_offline_scan(const char *root, bool all_accounts, size_t *count);
const char *nw_offline_scan_path(void *list, size_t index);
void nw_offline_scan_free(void *list);
uint8_t *nw_offline_metadata(const char *path, size_t *count);
void nw_offline_metadata_free(uint8_t *bytes, size_t count);
bool nw_offline_copy(const char *source, const char *staging, int64_t expected);
bool nw_offline_remove(const char *directory, const char *id);
typedef struct NWTogetherRow { uint64_t id, artist; size_t offset; bool invalid; } NWTogetherRow;
size_t nw_together_diverse(const NWTogetherRow *rows, size_t count, const uint64_t *skip, size_t skip_count, size_t *out, size_t capacity);
size_t nw_together_seeds(const uint64_t *ids, size_t count, size_t *out, size_t capacity);

/* Download task registry; caller serializes access with the existing state lock. */
void *nw_download_registry_new(void);
void nw_download_registry_free(void *registry);
size_t nw_download_registry_count(void *registry);
const char *nw_download_registry_key(void *registry, size_t index);
int64_t nw_download_registry_get(void *registry, const char *key);
void nw_download_registry_set(void *registry, const char *key, int64_t id);
void nw_download_registry_retire(void *registry, int64_t id);
bool nw_download_registry_retired(void *registry, int64_t id);
bool nw_download_registry_owns(void *registry, const char *key, int64_t id, bool exists);
double nw_download_fraction(int64_t bytes, int64_t expected);
bool nw_download_progress_changed(double previous, double next);
bool nw_download_preparing(const char *status);
typedef struct NWFavoriteSource { uint64_t id; size_t offset; bool has_cover; } NWFavoriteSource;
typedef struct NWFavoriteChoice { size_t primary, cover; } NWFavoriteChoice;
size_t nw_favorite_sources(const NWFavoriteSource *rows, size_t n, const uint64_t *preferred, size_t pn, const uint64_t *allowed, size_t an, NWFavoriteChoice *out, size_t capacity);

/* Typed JSON wire responses. Borrowed strings live until nw_wire_free. */
void *nw_wire_parse(uint32_t kind, const uint8_t *bytes, size_t count);
void nw_wire_free(void *response);
const uint8_t *nw_wire_string(void *response, size_t field, size_t *length);
size_t nw_wire_rows(void *response);
const uint8_t *nw_wire_row(void *response, size_t row, size_t column, size_t *length);
int32_t nw_wire_flag(void *response, size_t field);
bool nw_wire_integer(void *response, size_t field, int64_t *out);
bool nw_wire_number(void *response, size_t field, double *out);

size_t nw_wire_track_count(void *response);
const uint8_t *nw_wire_track_string(void *response, size_t row, uint32_t field, size_t *length);
int32_t nw_wire_track_flag(void *response, size_t row, uint32_t field);
bool nw_wire_track_integer(void *response, size_t row, uint32_t field, int64_t *out);
bool nw_wire_track_duration(void *response, size_t row, double *out);

/* Borrowed lyrics handle: retain response, do not free separately. */
const void *nw_wire_lyrics(void *response, int64_t track);
const uint8_t *nw_lyrics_wire_string(const void *lyrics, uint32_t field, size_t *length);
int32_t nw_lyrics_wire_flag(const void *lyrics, uint32_t field);
bool nw_lyrics_wire_retry(const void *lyrics, double *out);
bool nw_lyrics_wire_revision(const void *lyrics, int64_t *out);
int64_t nw_lyrics_wire_lines(const void *lyrics);
const uint8_t *nw_lyrics_wire_line(const void *lyrics, size_t row, double *time, size_t *length);
int64_t nw_lyrics_wire_words(const void *lyrics, size_t row);
const uint8_t *nw_lyrics_wire_word(const void *lyrics, size_t row, size_t index, size_t *length);
bool nw_lyrics_wire_word_time(const void *lyrics, size_t row, size_t index, uint32_t field, double *out);

size_t nw_favorite_missing(const uint64_t *order, size_t count, const uint64_t *known, size_t known_count, const uint64_t *members, size_t member_count, uint64_t *out, size_t capacity);
size_t nw_audio_queue_start(size_t count, size_t selected, size_t limit);
void nw_audio_install_item(void *player, void *item, bool start);
void *nw_recovery_new(void);
void nw_recovery_free(void *state);
size_t nw_recovery_attempts(void *state);
bool nw_recovery_pending(void *state);
uint32_t nw_recovery_schedule(void *state, size_t limit, uint64_t *ticket, size_t *offset);
bool nw_recovery_fire(void *state, uint64_t ticket);
void nw_recovery_cancel(void *state, bool reset);
bool nw_audio_startup_extend(double elapsed, double buffered, double previous);
double nw_audio_startup_delay(bool first, double elapsed);
bool nw_audio_should_retry(bool playing, bool offline, bool transient, bool startup, int64_t attempts);
bool nw_audio_should_rebuild(bool paused_file, bool has_item, bool failed, bool recovery, bool error);
bool nw_audio_should_fade_pause(bool smooth, bool playing, bool audible, float gain);
double nw_audio_seek_tolerance(bool offline);
typedef struct NWLoudnessState { double average, gain; } NWLoudnessState;
NWLoudnessState nw_audio_loudness(double average, double gain, double rms, double strength);
float nw_audio_transport_ramp(float initial, float target, double elapsed, double span);
bool nw_audio_fast_start(bool playing, bool local, bool recovering, double position, bool online);
void *nw_audio_create_player(void *item);
void nw_audio_begin_play(void *player, float rate, bool immediate);
void *nw_queue_ids_new(void);
void nw_queue_ids_free(void *queue);
void nw_queue_ids_replace(void *queue, const uint8_t *bytes, size_t count);
int64_t nw_queue_ids_first(void *queue, const char *id);
bool nw_queue_ids_after(void *queue, const char *id, int64_t index);
size_t nw_queue_ids_ordered(void *queue, const uint8_t *ids, size_t count, int64_t index, size_t *out, size_t capacity);
void *nw_sound_cache_new(void);
void nw_sound_cache_set(void *cache, const char *key, bool enabled, const double *values, size_t count);
bool nw_sound_cache_get(void *cache, const char *key, bool *enabled, double *values, size_t count);
int64_t nw_queue_ids_next(void *queue, const uint8_t *ids, size_t count, int64_t index);
double nw_audio_initial_buffer(bool fast, double normal);
bool nw_audio_clock_started(double progress);
bool nw_audio_restore_buffer(double progress);
bool nw_offline_stage(const char *source, const char *destination, int64_t expected, bool consume_source);
#ifdef __cplusplus
}
#endif
#endif
