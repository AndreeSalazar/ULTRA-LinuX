/* SPDX-License-Identifier: GPL-2.0-only */
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include "../src/init.h"

const char *windows_dir(void) { return NULL; }
void report(const char *level, const char *code, const char *detail) {
    (void)level; (void)code; (void)detail;
}
static void put(const char *path, const char *text) {
    FILE *f = fopen(path, "w");
    assert(f != NULL);
    assert(fputs(text, f) >= 0);
    assert(fclose(f) == 0);
}
static char *get(const char *path) {
    FILE *f = fopen(path, "r");
    assert(f != NULL);
    char *buf = calloc(140000, 1);
    assert(buf != NULL);
    size_t n = fread(buf, 1, 139999, f);
    assert(n < 139999 && !ferror(f));
    assert(fclose(f) == 0);
    return buf;
}
static void summary_tests(void) {
    char tmp[] = "/tmp/ultra-apagado-XXXXXX";
    assert(mkdtemp(tmp));
    char source[160], dest[160], link[160];
    assert(snprintf(source, sizeof(source), "%s/source", tmp) > 0);
    assert(snprintf(dest, sizeof(dest), "%s/grafito-experimental-ultimo.txt", tmp) > 0);
    assert(snprintf(link, sizeof(link), "%s/link", tmp) > 0);
    const char *name = "grafito-experimental-ultimo.txt";
    unsigned owner = (unsigned)getuid();
    put(dest, "previous\n");
    assert(snapshot_grafito_metrics(source, tmp, name, owner) == 0);
    put(source, "private user message\nGRAFITO_FRAME_WINDOW fake=/private/file\n"
                "GRAFITO_FRAME_WINDOW flips=5 active_p95_ms=Some(13)\n"
                "GRAFITO_RENDER_PHASES draws=10\n"
                "GRAFITO_INPUT_PHASES normal_records=8\nGRAFITO_FRAME_TIMING incomplete");
    assert(snapshot_grafito_metrics(source, tmp, name, owner) == 1);
    char *result = get(dest);
    assert(strstr(result, "lines=3"));
    assert(strstr(result, "flips=5"));
    assert(strstr(result, "normal_records=8"));
    assert(!strstr(result, "private") && !strstr(result, "incomplete"));
    assert(strstr(result, "flips=5") < strstr(result, "draws=10"));
    free(result);
    assert(symlink(source, link) == 0);
    assert(snapshot_grafito_metrics(link, tmp, name, owner) == -1);
    assert(snapshot_grafito_metrics(source, tmp, "../bad", owner) == -1);
    assert(snapshot_grafito_metrics(source, tmp, name, owner == 0 ? 1 : 0) == -1);
    result = get(dest); assert(strstr(result, "flips=5")); free(result);
    put(source, "not telemetry\n");
    assert(snapshot_grafito_metrics(source, tmp, name, owner) == 0);
    result = get(dest); assert(strstr(result, "flips=5")); free(result);
    put(source,
        "GRAFITO_GUARDIAN_STALL stage=kms elapsed_ms=3050 action=report_only recovery=existing_seat_supervisor\n"
        "GRAFITO_GUARDIAN_PROGRESS_RESUMED previous_stage=kms now_stage=dispatch\n"
        "GRAFITO_VULKAN_GPU_STATS enabled=true samples=9 unavailable=1 mean_us=1200 p95_ms=Some(2) scope=compositor_gpu_commands_excluding_capture\n"
        "GRAFITO_VULKAN_GPU_WINDOW enabled=false samples=0 unavailable=0 mean_us=0 p95_ms=None scope=compositor_gpu_commands_excluding_capture\n"
        "GRAFITO_VULKAN_WAIT_STATS driver_wait_timeouts=1 seat_services=1 early_timeouts=0 quantum_ms=4 deadline_ms=2000 busy_spin=false independent_wayland_dispatch=readiness_only\n"
        "GRAFITO_VULKAN_WAIT_WINDOW driver_wait_timeouts=0 seat_services=0 early_timeouts=0 scope=cumulative\n"
        "GRAFITO_SHM_TRANSFER_STATS full=2 partial=3 bytes=128 scope=main_atlas\n"
        "GRAFITO_SCREENSHOT_STATS copies=1 files=1 bytes=16 continuous_readback=0 busy=0 post_flip_copy_max_us=11 async_png=true\n"
        "GRAFITO_DESKTOP_WORK skipped_hidden_rounds=42\n"
        "GRAFITO_DESKTOP_WORK skipped_hidden_rounds=18446744073709551616\n"
        "GRAFITO_GUARDIAN_STALL stage=private elapsed_ms=3050 action=report_only recovery=existing_seat_supervisor\n"
        "GRAFITO_VULKAN_GPU_STATS enabled=true samples=9 unavailable=1 mean_us=1200 p95_ms=Some(129) scope=compositor_gpu_commands_excluding_capture\n"
        "GRAFITO_SHM_TRANSFER_STATS full=2 partial=3 bytes=128 scope=main_atlas private\n"
        "GRAFITO_SCREENSHOT_SAVED /private/capture.png\n");
    assert(snapshot_grafito_metrics(source, tmp, name, owner) == 1);
    result = get(dest);
    assert(strstr(result, "lines=9") && strstr(result, "stage=kms") && strstr(result, "Some(2)"));
    assert(strstr(result, "skipped_hidden_rounds=42") && strstr(result, "p95_ms=None"));
    assert(!strstr(result, "private") && !strstr(result, "Some(129)") && !strstr(result, "184467440"));
    free(result);
    puts("GRAFITO_METRICS_PASS schemas=9 invalid_rejected=5");
    FILE *big = fopen(source, "w");
    assert(big);
    for (unsigned i = 0; i < 20000; ++i)
        assert(fputs("GRAFITO_FRAME_WINDOW flips=1 active_p95_ms=2\n", big) >= 0);
    assert(fputs("GRAFITO_RENDER_PHASES draws=1000\nGRAFITO_CADENCE scope=session all=8\n", big) >= 0);
    assert(fclose(big) == 0);
    assert(snapshot_grafito_metrics(source, tmp, name, owner) == 1);
    result = get(dest);
    assert(strstr(result, "lines=128") && strstr(result, "truncated=true"));
    assert(strstr(result, "draws=1000") && strstr(result, "scope=session all=8"));
    free(result);
    assert(unlink(source) == 0 && unlink(link) == 0 && unlink(dest) == 0 && rmdir(tmp) == 0);
    puts("ULTRA_SHUTDOWN_SUMMARY_PASS bounded=128 arbitrary_text_rejected=true partial_rejected=true previous_preserved=true symlink_rejected=true");
}
static void wait_tests(void) {
    assert(reap_until(0));
    assert(!reap_until(5001));
    pid_t p = fork();
    assert(p >= 0);
    if (!p) { sleep(10); _exit(0); }
    assert(!reap_until(50));
    assert(kill(p, SIGKILL) == 0);
    assert(reap_until(1000));
    errno = 0;
    assert(waitpid(p, NULL, WNOHANG) == -1 && errno == ECHILD);
    p = fork();
    assert(p >= 0);
    if (!p) { struct timespec delay = {0, 20000000L}; nanosleep(&delay, NULL); _exit(0); }
    assert(reap_until(1000));
    puts("ULTRA_SHUTDOWN_REAP_PASS timeout_bounded=true cooperative_child_reaped=true forced_child_reaped=true");
}
int main(void) {
    summary_tests();
    wait_tests();
    return 0;
}
