#ifndef HILEN_NET_H
#define HILEN_NET_H
#include <stddef.h>
#include "result.h"

typedef struct HilenSocket {
    _Atomic int refs;
    _Atomic bool stopped;
    int fd;
} HilenSocket;

HilenSocket *hl_unix_open(const char *path, int32_t server);
HilenSocket *tcp_open(const char *address, int64_t port, int32_t server);
HilenSocket *tcp_take(HilenSocket *listener);
void tcp_retain(HilenSocket *socket);
void tcp_release(HilenSocket *socket);
int32_t tcp_fd(HilenSocket *socket);
int64_t tcp_port(HilenSocket *socket);
int64_t tcp_ready(HilenSocket *socket);
bool tcp_stopped(HilenSocket *socket);
void tcp_stop(HilenSocket *socket);
void tcp_wake_acceptors(HilenSocket *socket);
int32_t tcp_wait_accept(HilenSocket *socket, double seconds);
void tcp_cancel(HilenSocket *socket);
int32_t hilen_net_wait(int32_t fd, int32_t writing, double seconds);
int64_t tcp_read_buffer(int32_t fd, uint8_t *data, size_t count);
int64_t tcp_send_buffer(int32_t fd, const uint8_t *data, size_t count, int64_t offset);
Text hilen_tcp_error(void);
Result_Text hilen_tcp_receive(int32_t fd);
int64_t hilen_tcp_send(int32_t fd, TextView data, int64_t offset);
void *hl_net_lookup(const char *host, int32_t version);
const char *hl_net_lookup_poll(void *handle, double seconds);
void hl_net_lookup_drop(void *handle);
const char *hl_net_lookup_error(void);
const char *hl_address(HilenSocket *s, int32_t remote);
const char *hl_interface(int64_t index);
HilenSocket *hl_udp_open(const char *address, int64_t port, int32_t server);
#endif
