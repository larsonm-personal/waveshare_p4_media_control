#define PUCK_TEST
#include "../esphome/iotorero_history/history.h"
#ifdef NDEBUG
#undef NDEBUG // Keep assertions enabled in the Release test target.
#endif
#include <cassert>
#include <cstdio>
int main() {
    puck_ir::Ring r;
    assert(!r.get(1));
    r.push({}, 1);
    r.push(std::vector<int32_t>(7169), 2);
    assert(r.dropped == 2);
    std::vector<int32_t> x = {9000, -4500};
    uint32_t code = 0xbe41ef10;
    for (int i = 0; i < 32; i++) {
        x.push_back(560);
        x.push_back((code & (1u << i)) ? -1690 : -560);
    }
    x.push_back(560);
    r.push(x, 0xfffffff0);
    x[2] = 580;
    r.push(x, 20);
    uint32_t bits;
    const bool decoded = r.nec(r.at(1), bits);
    assert(r.at(1).similar && decoded && bits == code);
    r.clear();
    assert(!r.get(2) && r.last == 2);
    for (int i = 1; i <= 2000; i++) {
        int n = (i * 137) % 390 + 1;
        r.push(std::vector<int32_t>(n, i), i);
        assert(r.used <= 7168 && r.count <= 128 && !r.get(r.last - r.count));
        for (int j = 0; j < r.count; j++) {
            auto& p = r.at(j);
            assert(r.get(p.seq) == &p);
            for (int k = 0; k < p.length; k++)
                assert(r.sample(p, k) == p.seq - 2);
        }
    }
    r.push(std::vector<int32_t>(7168, 1), 100);
    assert(r.count == 1 && r.used == 7168);
    for (int i = 0; i < 130; i++)
        r.push({100, -200}, i);
    assert(r.count == 128 && r.used == 256);
    printf("OK: %zu bytes\n", sizeof(r));
}
