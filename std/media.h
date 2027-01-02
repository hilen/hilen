#ifndef HILEN_MEDIA_H
#define HILEN_MEDIA_H
#include "abi.h"
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

typedef void *HlCamera;
HILEN_CALL int32_t hl_camera_count(void);
HILEN_CALL const char* hl_camera_name(int32_t index);
HILEN_CALL HlCamera hl_camera_open(int32_t index);
HILEN_CALL void hl_camera_drop(HlCamera camera);
HILEN_CALL int64_t hl_camera_size(HlCamera camera);
HILEN_CALL bool hl_camera_read(HlCamera camera, uint8_t *rgba, size_t count);
HILEN_CALL const char* hl_camera_error(void);
HILEN_CALL void hl_media_set(const char* title, const char* artist, const char* album, double duration);
HILEN_CALL void hl_media_playback(bool playing, double position);
HILEN_CALL void hl_media_command(int32_t kind, double position);
HILEN_CALL int32_t hl_media_next(void);
HILEN_CALL double hl_media_take(void);
HILEN_CALL bool hl_media_matches(const char* title, double duration, double position, bool playing);
HILEN_CALL void hl_media_clear(void);
HILEN_CALL bool hl_media_empty(void);
typedef void *HlPlayback;
HILEN_CALL HlPlayback hl_playback_new(double volume);
HILEN_CALL void hl_playback_drop(HlPlayback handle);
HILEN_CALL bool hl_playback_append(HlPlayback handle, const uint8_t *pcm, size_t count);
HILEN_CALL bool hl_playback_start(HlPlayback handle);
HILEN_CALL double hl_playback_time(HlPlayback handle);
typedef void *HlMovie;
HILEN_CALL HlMovie hl_movie_open(const char *path, int32_t w, int32_t h, double fps, int64_t bitrate);
HILEN_CALL bool hl_movie_video(HlMovie movie, const uint8_t *rgba, size_t count, int64_t frame);
HILEN_CALL bool hl_movie_audio(HlMovie movie, const uint8_t *samples, size_t count);
HILEN_CALL bool hl_movie_finish(HlMovie movie, double seconds);
HILEN_CALL void hl_movie_drop(HlMovie movie);

struct VoskModel;
struct VoskRecognizer;
HILEN_CALL struct VoskModel* vosk_model_new(const char *path);
HILEN_CALL void vosk_model_free(struct VoskModel *model);
HILEN_CALL struct VoskRecognizer* vosk_recognizer_new(struct VoskModel *model, float rate);
HILEN_CALL void vosk_recognizer_free(struct VoskRecognizer *recognizer);
HILEN_CALL int vosk_recognizer_accept_waveform(struct VoskRecognizer *recognizer, const char *data, int length);
HILEN_CALL const char* vosk_recognizer_partial_result(struct VoskRecognizer *recognizer);
HILEN_CALL const char* vosk_recognizer_result(struct VoskRecognizer *recognizer);
HILEN_CALL const char* vosk_recognizer_final_result(struct VoskRecognizer *recognizer);
#endif
