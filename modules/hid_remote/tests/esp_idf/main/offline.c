#include <stdlib.h>
#include <nimble/transport.h>

// Test-only substitute for the controller transport. Fail the check if
// initialization ever starts sending HCI commands or link data.
void ble_transport_ll_init(void) {}
// The NimBLE transport ABI requires a mutable buffer.
// cppcheck-suppress constParameterPointer
int ble_transport_to_ll_cmd_impl(void* buf) {
    abort();
}
// The NimBLE transport ABI requires a mutable buffer.
// cppcheck-suppress constParameterPointer
int ble_transport_to_ll_acl_impl(struct os_mbuf* om) {
    abort();
}
