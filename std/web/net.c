#include "hilen_net.h"

static const char *const NO_SOCKETS = "a browser has no sockets";

Text hilen_tcp_error(void) { return Text_of_c(NO_SOCKETS); }
const char *hl_net_lookup_error(void) { return NO_SOCKETS; }

HilenSocket *tcp_open(const char *address, int64_t port, int32_t server) { return nullptr; }
HilenSocket *hl_udp_open(const char *address, int64_t port, int32_t server) { return nullptr; }
HilenSocket *hl_unix_open(const char *path, int32_t server) { return nullptr; }
void *hl_net_lookup(const char *host, int32_t version) { return nullptr; }
const char *hl_interface(int64_t index) { return nullptr; }

int32_t hilen_net_wait(int32_t fd, int32_t writing, double seconds) { return -1; }
int64_t tcp_read_buffer(int32_t fd, uint8_t *data, size_t count) { return -1; }
int64_t tcp_send_buffer(int32_t fd, const uint8_t *data, size_t count, int64_t offset) { return -1; }
int64_t hilen_tcp_send(int32_t fd, TextView data, int64_t offset) { return -1; }

Result_Text hilen_tcp_receive(int32_t fd) {
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { hilen_tcp_error() } };
}

// No socket ever opens, so nothing can call the functions that take one.
HilenSocket *tcp_take(HilenSocket *listener) { return nullptr; }
void tcp_retain(HilenSocket *socket) {}
void tcp_release(HilenSocket *socket) {}
int32_t tcp_fd(HilenSocket *socket) { return -1; }
int64_t tcp_port(HilenSocket *socket) { return -1; }
int64_t tcp_ready(HilenSocket *socket) { return -1; }
bool tcp_stopped(HilenSocket *socket) { return true; }
void tcp_stop(HilenSocket *socket) {}
void tcp_wake_acceptors(HilenSocket *socket) {}
int32_t tcp_wait_accept(HilenSocket *socket, double seconds) { return -1; }
void tcp_cancel(HilenSocket *socket) {}
const char *hl_net_lookup_poll(void *handle, double seconds) { return nullptr; }
void hl_net_lookup_drop(void *handle) {}
const char *hl_address(HilenSocket *socket, int32_t remote) { return ""; }
