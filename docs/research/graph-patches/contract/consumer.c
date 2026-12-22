// Each verification runs in a fresh process against the newly built cdylib.
#include <stdint.h>
#include <stdio.h>

extern uint32_t craft_tasks_count_v1(uint64_t done, uint64_t present);

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    int open = argv[1][0] == '1';
    for (uint64_t done = 0; done < 256; ++done) {
        for (uint64_t mask = 0; mask < 256; ++mask) {
            uint32_t expected = 0;
            for (int bit = 0; bit < 8; ++bit) {
                if (((mask >> bit) & 1) && (((done >> bit) & 1) != (unsigned)open))
                    ++expected;
            }
            if (craft_tasks_count_v1(done, mask) != expected) {
                fputs("Wrong count or a stale build\n", stderr);
                return 1;
            }
        }
    }
    uint64_t high = UINT64_C(1) << 63;
    if (craft_tasks_count_v1(high, UINT64_MAX) != (open ? 63u : 1u)) return 1;
    if (craft_tasks_count_v1(high, high) != (open ? 0u : 1u)) return 1;
    // Same five-row edit and undo as in the gallery.
    if (craft_tasks_count_v1(1, 31) != (open ? 4u : 1u)) return 1;
    return 0;
}
