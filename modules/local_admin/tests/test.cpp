#include "access.h"
#include <cstdio>
#include <cstdlib>

static void check(bool ok, const char* test) {
    if (!ok) {
        std::fprintf(stderr, "Failed %s\n", test);
        std::exit(1);
    }
}

int main() {
    using namespace local_admin;
    constexpr Subnet subnet{{192, 0, 2, 128}, 25};
    constexpr uint8_t trusted[] = {192, 0, 2, 129}, guest[] = {192, 0, 2, 127};
    constexpr uint8_t mapped[] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 192, 0, 2, 129};
    constexpr uint8_t native[] = {0x20, 1, 0xd, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 2, 129};
    check(subnet.allows(trusted) && !subnet.allows(guest), "partial-byte subnet");
    check(subnet.allows(mapped) && !subnet.allows(native), "mapped and native IPv6 peers");
    check(!Subnet{}.allows(trusted), "missing subnet");

    const Station wifi{"st1", "Room", {10, 0, 0, 161}, {255, 255, 255, 224}};
    constexpr uint8_t same[] = {10, 0, 0, 190}, other[] = {10, 0, 0, 159};
    check(wifi.lan("Room").allows(same) && !wifi.lan("Room").allows(other), "station /27 lease");
    check(!wifi.lan("Guest").allows(same) && !Station{}.lan("").allows(same), "wrong or missing Wi-Fi");
    auto changed = wifi;
    changed.address[3]++;
    check(changed != wifi, "new IP on the same subnet");
    changed.mask = {255, 0, 255, 0};
    check(!changed.lan("Room").allows(same), "invalid mask");
    changed.mask = {};
    check(!changed.lan("Room").allows(same), "missing mask");

    LoginLimit limit;
    uint64_t t = 500;
    for (auto wait : {1u, 2u, 4u, 8u, 10u, 10u}) {
        check(!limit.retryAfter(t), "allow at deadline");
        limit.record(t, false);
        check(limit.retryAfter(t) == wait, "exponential delay");
        t += wait * 1000;
        check(limit.retryAfter(t - 1) == 1, "refuse just before deadline");
    }
    limit.record(t, true);
    check(limit.retryAfter(t + 999) && !limit.retryAfter(t + 1000), "success enforces one second");
    limit.record(t + 1000, false);
    check(limit.retryAfter(t + 1000) == 1, "success resets backoff");

    Window w;
    constexpr uint64_t start = 1234, end = start + 3600000;
    check(!w.signIn(start, "one", "a"), "closed by default");
    w.open(start);
    check(w.remaining(start) == 3600 && w.remaining(end - 1) == 1, "one hour countdown");
    check(w.signIn(end - 1, "one", "a"), "sign in near expiry");
    check(!w.signIn(end, "three", "c"), "no second login");
    check(!w.claim(end, "one", "a") && !w.authenticated(end, "one"), "absolute expiry");
    w.open(end);
    check(w.signIn(end, "two", "b"), "reopen");
    check(!w.signIn(end, "three", "c"), "no second login");
    check(!w.claim(end, "one", "a") && !w.claim(end, "two", "a"), "stale session and grant");
    check(w.permits(end, "two", "b") && !w.permits(end, "two", "a"), "validate without consuming the write");
    check(w.claim(end, "two", "b"), "first write");
    check(!w.claim(end, "two", "b"), "one write");
    check(!w.permits(end, "two", "b"), "a successful write also blocks editing");
    check(w.authenticated(end, "two"), "read pending status after write");
    w.close();
    check(!w.authenticated(end, "two"), "manual close");
}
