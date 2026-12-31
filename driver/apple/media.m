#import <AVFoundation/AVFoundation.h>
#include "std/media.h"

@interface HilenCamera : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate>
@property(nonatomic,strong) AVCaptureSession *session;
@property(nonatomic,strong) NSData *pixels;
@property(nonatomic) int64_t extent;
@end

@implementation HilenCamera
- (void)captureOutput:(AVCaptureOutput *)output didOutputSampleBuffer:(CMSampleBufferRef)sample
       fromConnection:(AVCaptureConnection *)connection {
    @autoreleasepool {
        CVPixelBufferRef buffer = CMSampleBufferGetImageBuffer(sample);
        if (!buffer || CVPixelBufferGetPixelFormatType(buffer) != kCVPixelFormatType_32BGRA) return;
        size_t w = CVPixelBufferGetWidth(buffer), h = CVPixelBufferGetHeight(buffer);
        if (!w || !h || w > 8192 || h > 8192) return;
        NSMutableData *frame = [NSMutableData dataWithLength:w*h*4];
        if (!frame || CVPixelBufferLockBaseAddress(buffer, kCVPixelBufferLock_ReadOnly)) return;
        const uint8_t *src = CVPixelBufferGetBaseAddress(buffer);
        uint8_t *dst = frame.mutableBytes;
        for (size_t y = 0; y < h; ++y) {
            for (size_t x = 0; x < w; ++x) {
                dst[0] = src[4*x+2];
                dst[1] = src[4*x+1];
                dst[2] = src[4*x];
                dst[3] = 255;
                dst += 4;
            }
            src += CVPixelBufferGetBytesPerRow(buffer);
        }
        CVPixelBufferUnlockBaseAddress(buffer, kCVPixelBufferLock_ReadOnly);
        @synchronized(self) {
            self.extent = ((int64_t)w << 32) | h;
            self.pixels = frame;
        }
    }
}
@end

static NSArray<AVCaptureDevice *> *cameras(void) {
    return [AVCaptureDevice devicesWithMediaType:AVMediaTypeVideo];
}

static _Thread_local char camera_message[512];
static _Thread_local char camera_name[512];
int32_t hl_camera_count(void) {
    @autoreleasepool { return (int32_t)cameras().count; }
}

const char *hl_camera_name(int32_t index) {
    @autoreleasepool {
        NSArray<AVCaptureDevice *> *devices = cameras();
        if ((NSUInteger)index >= devices.count) return "";
        snprintf(camera_name, sizeof camera_name, "%s", devices[index].localizedName.UTF8String);
        return camera_name;
    }
}

const char *hl_camera_error(void) { return camera_message; }

HlCamera hl_camera_open(int32_t index) {
    @autoreleasepool {
        NSArray<AVCaptureDevice *> *devices = cameras();
        if ((NSUInteger)index >= devices.count) {
            strcpy(camera_message, "camera unavailable");
            return NULL;
        }
        if ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo] != AVAuthorizationStatusAuthorized) {
            strcpy(camera_message, "camera permission required");
            return NULL;
        }
        NSError *error = nil;
        AVCaptureDeviceInput *input = [AVCaptureDeviceInput deviceInputWithDevice:devices[index] error:&error];
        AVCaptureVideoDataOutput *output = [AVCaptureVideoDataOutput new];
        output.alwaysDiscardsLateVideoFrames = YES;
        output.videoSettings = @{(id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA)};
        HilenCamera *camera = [HilenCamera new];
        camera.session = [AVCaptureSession new];
        if (!input || ![camera.session canAddInput:input]) {
            strcpy(camera_message, "cannot connect to camera");
            return NULL;
        }
        [camera.session addInput:input];
        if (![camera.session canAddOutput:output]) {
            strcpy(camera_message, "unsupported camera output");
            return NULL;
        }
        [camera.session addOutput:output];
        [output setSampleBufferDelegate:camera queue:dispatch_queue_create("hilen.camera", DISPATCH_QUEUE_SERIAL)];
        [camera.session startRunning];
        if (!camera.session.running) {
            strcpy(camera_message, "camera did not start");
            return NULL;
        }
        return (__bridge_retained void *)camera;
    }
}

void hl_camera_drop(HlCamera handle) {
    @autoreleasepool {
        HilenCamera *camera = (__bridge_transfer HilenCamera *)handle;
        [camera.session stopRunning];
        for (AVCaptureVideoDataOutput *output in camera.session.outputs)
            [output setSampleBufferDelegate:nil queue:NULL];
    }
}

int64_t hl_camera_size(HlCamera handle) {
    HilenCamera *camera = (__bridge HilenCamera *)handle;
    @synchronized(camera) { return camera.pixels ? camera.extent : 0; }
}

bool hl_camera_read(HlCamera handle, uint8_t *rgba, size_t count) {
    HilenCamera *camera = (__bridge HilenCamera *)handle;
    @synchronized(camera) {
        if (!camera.pixels || camera.pixels.length != count) return false;
        memcpy(rgba, camera.pixels.bytes, count);
        camera.pixels = nil;
        return true;
    }
}
#import <MediaPlayer/MediaPlayer.h>

__asm__(".linker_option \"-framework\", \"MediaPlayer\"");
__asm__(".linker_option \"-framework\", \"Foundation\"");
__asm__(".linker_option \"-lobjc\"");

static NSMutableArray<NSArray*>* bindings;
static NSMutableArray<NSArray<NSNumber*>*>* commands;

void hl_media_command(int32_t kind, double position) {
    @synchronized (commands) {
        [commands addObject:@[@(kind), @(position)]];
    }
}

static void bind_command(MPRemoteCommand* command, int32_t kind) {
    command.enabled = YES;
    id handler = [command addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent* event) {
        double seconds = 0;
        if ([event isKindOfClass:MPChangePlaybackPositionCommandEvent.class])
            seconds = ((MPChangePlaybackPositionCommandEvent*)event).positionTime;
        hl_media_command(kind, seconds);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [bindings addObject:@[command, handler]];
}

void hl_media_set(const char* title, const char* artist, const char* album, double duration) {
    @autoreleasepool {
        if (!bindings) {
            bindings = [NSMutableArray new];
            commands = [NSMutableArray new];
            MPRemoteCommandCenter* center = MPRemoteCommandCenter.sharedCommandCenter;
            bind_command(center.playCommand, 1);
            bind_command(center.pauseCommand, 2);
            bind_command(center.togglePlayPauseCommand, 3);
            bind_command(center.stopCommand, 4);
            bind_command(center.nextTrackCommand, 5);
            bind_command(center.previousTrackCommand, 6);
            bind_command(center.changePlaybackPositionCommand, 7);
        }
        NSMutableDictionary* info = [NSMutableDictionary dictionary];
        if (*title) info[MPMediaItemPropertyTitle] = @(title);
        if (*artist) info[MPMediaItemPropertyArtist] = @(artist);
        if (*album) info[MPMediaItemPropertyAlbumTitle] = @(album);
        if (duration > 0) info[MPMediaItemPropertyPlaybackDuration] = @(duration);
        MPNowPlayingInfoCenter.defaultCenter.nowPlayingInfo = info;
    }
}

void hl_media_playback(bool playing, double position) {
    @autoreleasepool {
        MPNowPlayingInfoCenter* center = MPNowPlayingInfoCenter.defaultCenter;
        NSMutableDictionary* info = [center.nowPlayingInfo mutableCopy];
        info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(position);
        info[MPNowPlayingInfoPropertyPlaybackRate] = @(playing ? 1.0 : 0.0);
        center.nowPlayingInfo = info;
        center.playbackState = playing ? MPNowPlayingPlaybackStatePlaying : MPNowPlayingPlaybackStatePaused;
    }
}

int32_t hl_media_next(void) {
    @synchronized (commands) {
        return commands.firstObject.firstObject.intValue;
    }
}

double hl_media_take(void) {
    @synchronized (commands) {
        double position = commands.firstObject.lastObject.doubleValue;
        if (commands.count) [commands removeObjectAtIndex:0];
        return position;
    }
}

bool hl_media_matches(const char* title, double duration, double position, bool playing) {
    @autoreleasepool {
        MPNowPlayingInfoCenter* center = MPNowPlayingInfoCenter.defaultCenter;
        NSDictionary* info = center.nowPlayingInfo;
        return [info[MPMediaItemPropertyTitle] isEqualToString:@(title)]
            && [info[MPMediaItemPropertyPlaybackDuration] doubleValue] == duration
            && [info[MPNowPlayingInfoPropertyElapsedPlaybackTime] doubleValue] == position
            && (center.playbackState == MPNowPlayingPlaybackStatePlaying) == playing;
    }
}

void hl_media_clear(void) {
    @autoreleasepool {
        for (NSArray* binding in bindings) {
            MPRemoteCommand* command = binding.firstObject;
            [command removeTarget:binding.lastObject];
        }
        bindings = nil;
        @synchronized (commands) { [commands removeAllObjects]; }
        MPNowPlayingInfoCenter* center = MPNowPlayingInfoCenter.defaultCenter;
        center.nowPlayingInfo = nil;
        center.playbackState = MPNowPlayingPlaybackStateStopped;
    }
}

bool hl_media_empty(void) {
    @autoreleasepool { return MPNowPlayingInfoCenter.defaultCenter.nowPlayingInfo == nil; }
}

@interface HilenPlayback : NSObject
@property(nonatomic,strong) AVAudioEngine *engine;
@property(nonatomic,strong) AVAudioPlayerNode *player;
@property(nonatomic,strong) AVAudioFormat *format;
@property(nonatomic) int64_t frames;
@end

@implementation HilenPlayback
@end

HlPlayback hl_playback_new(double volume) {
    @autoreleasepool {
        HilenPlayback *audio = [HilenPlayback new];
        audio.engine = [AVAudioEngine new];
        audio.player = [AVAudioPlayerNode new];
        audio.player.volume = volume;
        audio.format = [[AVAudioFormat alloc] initStandardFormatWithSampleRate:48000 channels:2];
        [audio.engine attachNode:audio.player];
        [audio.engine connect:audio.player to:audio.engine.mainMixerNode format:audio.format];
        return (__bridge_retained void *)audio;
    }
}

void hl_playback_drop(HlPlayback handle) {
    @autoreleasepool {
        HilenPlayback *audio = (__bridge_transfer HilenPlayback *)handle;
        [audio.player stop];
        [audio.engine stop];
    }
}

bool hl_playback_append(HlPlayback handle, const uint8_t *pcm, size_t count) {
    if (count % 4) return false;
    HilenPlayback *audio = (__bridge HilenPlayback *)handle;
    while (count) {
        @autoreleasepool {
            unsigned frames = (unsigned)MIN(count/4, 16384);
            AVAudioPCMBuffer *buffer = [[AVAudioPCMBuffer alloc] initWithPCMFormat:audio.format frameCapacity:frames];
            if (!buffer) return false;
            buffer.frameLength = frames;
            for (unsigned i = 0; i < frames; ++i) {
                for (int c = 0; c < 2; ++c, pcm += 2)
                    buffer.floatChannelData[c][i] = (int16_t)(pcm[0] | (pcm[1]<<8)) / 32768.f;
            }
            [audio.player scheduleBuffer:buffer completionHandler:nil];
            audio.frames += frames;
            count -= frames * 4;
        }
    }
    return true;
}

bool hl_playback_start(HlPlayback handle) {
    @autoreleasepool {
        HilenPlayback *audio = (__bridge HilenPlayback *)handle;
        if (![audio.engine startAndReturnError:nil]) return false;
        [audio.player play];
        return true;
    }
}

double hl_playback_time(HlPlayback handle) {
    @autoreleasepool {
        HilenPlayback *audio = (__bridge HilenPlayback *)handle;
        AVAudioTime *time = audio.player.lastRenderTime;
        AVAudioTime *played = time ? [audio.player playerTimeForNodeTime:time] : nil;
        return played && played.sampleRate > 0 ? MIN(audio.frames/48000., MAX(0.,played.sampleTime/played.sampleRate)) : 0.;
    }
}

@interface HilenMovie : NSObject
@property(nonatomic,strong) AVAssetWriter *writer;
@property(nonatomic,strong) AVAssetWriterInput *video;
@property(nonatomic,strong) AVAssetWriterInput *sound;
@property(nonatomic,strong) AVAssetWriterInputPixelBufferAdaptor *frames;
@property(nonatomic,strong) NSURL *temporary;
@property(nonatomic,strong) NSURL *destination;
@property(nonatomic) double fps;
@property(nonatomic) int64_t samples;
@end

@implementation HilenMovie
- (void)dealloc {
    if (_writer.status == AVAssetWriterStatusWriting) [_writer cancelWriting];
    if (_temporary) [[NSFileManager defaultManager] removeItemAtURL:_temporary error:nil];
}
@end

HlMovie hl_movie_open(const char *path, int32_t w, int32_t h, double fps, int64_t bitrate) {
    @autoreleasepool {
        if (w < 2 || h < 2 || w > 8192 || h > 8192 || (w|h)&1 || !(fps>0 && fps<=240) || bitrate<=0) return NULL;
        HilenMovie *movie = [HilenMovie new];
        movie.fps = fps;
        movie.destination = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
        movie.temporary = [[movie.destination URLByDeletingLastPathComponent]
            URLByAppendingPathComponent:[NSUUID.UUID.UUIDString stringByAppendingString:@".mp4"]];
        movie.writer = [AVAssetWriter assetWriterWithURL:movie.temporary fileType:AVFileTypeMPEG4 error:nil];
        if (!movie.writer) return NULL;
        NSDictionary *settings = @{AVVideoCodecKey:AVVideoCodecTypeH264, AVVideoWidthKey:@(w), AVVideoHeightKey:@(h),
            AVVideoCompressionPropertiesKey:@{AVVideoAverageBitRateKey:@(bitrate),AVVideoExpectedSourceFrameRateKey:@(fps)}};
        movie.video = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:settings];
        NSDictionary *format = @{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_32BGRA),
            (id)kCVPixelBufferWidthKey:@(w), (id)kCVPixelBufferHeightKey:@(h)};
        movie.frames = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:movie.video
            sourcePixelBufferAttributes:format];
        movie.sound = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeAudio outputSettings:
            @{AVFormatIDKey:@(kAudioFormatMPEG4AAC),AVSampleRateKey:@48000,AVNumberOfChannelsKey:@2,AVEncoderBitRateKey:@128000}];
        if (![movie.writer canAddInput:movie.video]) return NULL;
        [movie.writer addInput:movie.video];
        if (![movie.writer canAddInput:movie.sound]) return NULL;
        [movie.writer addInput:movie.sound];
        if (![movie.writer startWriting]) return NULL;
        [movie.writer startSessionAtSourceTime:kCMTimeZero];
        return (__bridge_retained void *)movie;
    }
}

static bool movie_ready(HilenMovie *movie, AVAssetWriterInput *input) {
    for (int i=0; i<10000 && movie.writer.status == AVAssetWriterStatusWriting; i++) {
        if (input.readyForMoreMediaData) return true;
        [NSThread sleepForTimeInterval:.001];
    }
    return false;
}

bool hl_movie_video(HlMovie handle, const uint8_t *rgba, size_t count, int64_t frame) {
    @autoreleasepool {
        HilenMovie *movie = (__bridge HilenMovie *)handle;
        if (!movie_ready(movie,movie.video)) return false;
        CVPixelBufferRef buffer = NULL;
        if (!movie.frames.pixelBufferPool || CVPixelBufferPoolCreatePixelBuffer(NULL,movie.frames.pixelBufferPool,&buffer)) return false;
        size_t w = CVPixelBufferGetWidth(buffer), h = CVPixelBufferGetHeight(buffer);
        if (count != w*h*4 || CVPixelBufferLockBaseAddress(buffer,0)) {
            CVPixelBufferRelease(buffer);
            return false;
        }
        uint8_t *dest = CVPixelBufferGetBaseAddress(buffer);
        for (size_t y=0;y<h;y++) {
            for (size_t x=0;x<w;x++,rgba+=4) {
                dest[4*x] = rgba[2];
                dest[4*x+1] = rgba[1];
                dest[4*x+2] = rgba[0];
                dest[4*x+3] = 255;
            }
            dest += CVPixelBufferGetBytesPerRow(buffer);
        }
        CVPixelBufferUnlockBaseAddress(buffer,0);
        bool ok = [movie.frames appendPixelBuffer:buffer withPresentationTime:CMTimeMakeWithSeconds(frame/movie.fps,600000)];
        CVPixelBufferRelease(buffer);
        return ok;
    }
}

bool hl_movie_audio(HlMovie handle, const uint8_t *samples, size_t count) {
    @autoreleasepool {
        HilenMovie *movie = (__bridge HilenMovie *)handle;
        if (!count) return true;
        if (count%4 || !movie_ready(movie,movie.sound)) return false;
        AudioStreamBasicDescription desc = {48000,kAudioFormatLinearPCM,kAudioFormatFlagIsSignedInteger|kAudioFormatFlagIsPacked,4,1,4,2,16,0};
        CMAudioFormatDescriptionRef format = NULL;
        CMBlockBufferRef block = NULL;
        CMSampleBufferRef data = NULL;
        bool ok = !CMAudioFormatDescriptionCreate(NULL,&desc,0,NULL,0,NULL,NULL,&format)
            && !CMBlockBufferCreateWithMemoryBlock(NULL,NULL,count,NULL,NULL,0,count,0,&block)
            && !CMBlockBufferReplaceDataBytes(samples,block,0,count)
            && !CMAudioSampleBufferCreateReadyWithPacketDescriptions(NULL,block,format,count/4,
                CMTimeMake(movie.samples,48000),NULL,&data)
            && [movie.sound appendSampleBuffer:data];
        if (ok) movie.samples += count/4;
        if (data) CFRelease(data);
        if (block) CFRelease(block);
        if (format) CFRelease(format);
        return ok;
    }
}

bool hl_movie_finish(HlMovie handle, double seconds) {
    @autoreleasepool {
        HilenMovie *movie = (__bridge HilenMovie *)handle;
        [movie.writer endSessionAtSourceTime:CMTimeMakeWithSeconds(seconds,600000)];
        [movie.video markAsFinished];
        [movie.sound markAsFinished];
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        [movie.writer finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
        if (dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,30*NSEC_PER_SEC))) return false;
        if (movie.writer.status != AVAssetWriterStatusCompleted) return false;
        if (![[NSFileManager defaultManager] moveItemAtURL:movie.temporary toURL:movie.destination error:nil]) return false;
        movie.temporary = nil;
        return true;
    }
}

void hl_movie_drop(HlMovie handle) {
    @autoreleasepool {
        HilenMovie *movie = (__bridge_transfer HilenMovie *)handle;
        (void)movie;
    }
}
