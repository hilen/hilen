#ifndef HILEN_NET_H
#define HILEN_NET_H
#include <stddef.h>
#include "result.h"

#include "abi.h"
typedef struct HilenSocket {
    _Atomic int refs;
    _Atomic bool stopped;
    int fd;
} HilenSocket;

HILEN_CALL HilenSocket* hl_unix_open(const char* path, int32_t server);
HILEN_CALL HilenSocket* tcp_open(const char* address, int64_t port, int32_t server);
HILEN_CALL HilenSocket* tcp_take(HilenSocket* listener);
HILEN_CALL void tcp_retain(HilenSocket* socket);
HILEN_CALL void tcp_release(HilenSocket* socket);
HILEN_CALL int32_t tcp_fd(HilenSocket* socket);
HILEN_CALL HilenSocket* hl_net_duplicate(int32_t fd);
HILEN_CALL int32_t hl_net_peer_port(int32_t fd);
HILEN_CALL int32_t hl_net_retry(void);
HILEN_CALL int32_t hl_net_idle(int32_t fd);
HILEN_CALL char* hl_net_roots(void);
typedef bool (*HilenCertificateReader)(void** chain, const uint8_t** bytes, size_t* length);
#if defined(__ANDROID__) && defined(HILEN_MOBILE)
bool hl_android_verify_server(const char* host, void* chain, HilenCertificateReader next);
#endif
HILEN_CALL bool hl_net_use_system_trust(void);
HILEN_CALL bool hl_net_verify_server(const char* host, void* chain, HilenCertificateReader next);
HILEN_CALL int64_t tcp_port(HilenSocket* socket);
HILEN_CALL int64_t tcp_ready(HilenSocket* socket);
HILEN_CALL bool tcp_stopped(HilenSocket* socket);
HILEN_CALL void tcp_stop(HilenSocket* socket);
HILEN_CALL void tcp_wake_acceptors(HilenSocket* socket);
HILEN_CALL int32_t tcp_wait_accept(HilenSocket* socket, double seconds);
HILEN_CALL void tcp_cancel(HilenSocket* socket);
HILEN_CALL int32_t hilen_net_wait(int32_t fd, int32_t writing, double seconds);
HILEN_CALL int64_t tcp_read_buffer(int32_t fd, uint8_t* data, size_t count);
HILEN_CALL int64_t tcp_send_buffer(int32_t fd, const uint8_t* data, size_t count, int64_t offset);
HILEN_CALL Text hilen_tcp_error(void);
HILEN_CALL Result_Text hilen_tcp_receive(int32_t fd);
HILEN_CALL int64_t hilen_tcp_send(int32_t fd, TextView data, int64_t offset);
HILEN_CALL void* hl_net_lookup(const char* host, int32_t version);
HILEN_CALL const char* hl_net_lookup_poll(void* handle, double seconds);
HILEN_CALL void hl_net_lookup_drop(void* handle);
HILEN_CALL const char* hl_net_lookup_error(void);
HILEN_CALL const char* hl_address(HilenSocket* s, int32_t remote);
HILEN_CALL const char* hl_interface(int64_t index);
HILEN_CALL HilenSocket* hl_udp_open(const char* address, int64_t port, int32_t server);
#endif
