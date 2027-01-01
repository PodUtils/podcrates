// Linux: cc -O2 scripts/measure-start.c -o measure-start
// Run ./measure-start DIR [DIR ...] from the workspace. Each DIR has the
// same ten programs. The output gives one CSV row for each exec.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void check(int result, const char *what) {
    if (result < 0) {
        perror(what);
        exit(1);
    }
}

// Keep the port bound without a listener. No service can take it.
static char endpoint[64], server[80], target[80];
static void reserve(void) {
    int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    check(fd, "socket");
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t size = sizeof addr;
    check(bind(fd, (void *)&addr, size), "bind");
    check(getsockname(fd, (void *)&addr, &size), "getsockname");
    snprintf(endpoint, sizeof endpoint, "%s:%u", inet_ntoa(addr.sin_addr), ntohs(addr.sin_port));
    snprintf(server, sizeof server, "http://%s", endpoint);
    snprintf(target, sizeof target, "ssh=%s", endpoint);
}

struct line {
    const char *label;
    char *args[9];
};

#define COMMON(name) {"--version", {name, "--version"}}, \
                     {"--wrong", {name, "--wrong"}}, \
                     {"--help", {name, "--help"}}, \
                     {"man --no-pager", {name, "man", "--no-pager"}}

static struct line lines[] = {
    COMMON("podportal"),
    {"status --json", {"podportal", "status", "--json"}},
    {"status --json --socket missing", {"podportal", "status", "--json", "--socket", "missing"}},
    COMMON("podrelay"),
    {"pair --help", {"podrelay", "pair", "--help"}},
    {"conform --help", {"podrelay", "conform", "--help"}},
    {"conform ssh=CLOSED", {"podrelay", "conform", target}},
    {"docs LOCAL", {"podrelay", "docs", endpoint}},
    COMMON("podlab"),
    {"list", {"podlab", "list"}},
    COMMON("pod-release"),
    {"sums missing", {"pod-release", "sums", "missing"}},
    COMMON("pod-trial"),
    {"check missing out", {"pod-trial", "check", "missing", "out"}},
    COMMON("pod-fake-github"),
    {"--listen BUSY", {"pod-fake-github", "--listen", endpoint}},
    COMMON("pod-fake-githome"),
    {"source --server LOCAL", {"pod-fake-githome", "source", "--server", server}},
    COMMON("pod-harness"),
    {"--data FIXTURES", {"pod-harness", "--data", "crates/pod-harness/fixtures"}},
    COMMON("pod-services-watch"),
    {"--file missing", {"pod-services-watch", "--file", "missing"}},
    COMMON("pod-todo"),
    {"next", {"pod-todo", "next"}},
};

static struct timespec start;
static char path[4096];

// Share the clock reading. A separate stack keeps the parent stack intact.
static int launch(void *arg) {
    char *env[] = {"LC_ALL=C", NULL};
    alarm(10);
    if (dup2(1, 2) >= 0 && clock_gettime(CLOCK_MONOTONIC, &start) == 0)
        execve(path, arg, env);
    _exit(127);
}

static void run(FILE *out, int round, int dir, struct line *line) {
    static _Alignas(16) char stack[65536];
    int status;
    struct rusage usage;
    struct timespec end;
    int pid = clone(launch, stack + sizeof stack, CLONE_VM | CLONE_VFORK | SIGCHLD, line->args);
    check(pid, "clone");
    check(wait4(pid, &status, 0, &usage), "wait4");
    check(clock_gettime(CLOCK_MONOTONIC, &end), "clock");
    if (!WIFEXITED(status) || WEXITSTATUS(status) == 127) {
        fprintf(stderr, "%s %s failed (%d)\n", line->args[0], line->label, status);
        exit(1);
    }
    long long ns = (end.tv_sec - start.tv_sec) * 1000000000LL + end.tv_nsec - start.tv_nsec;
    if (round)
        fprintf(out, "%d,%d,%s,%s,%d,%lld,%ld,%ld\n", dir, round, line->args[0], line->label,
                WEXITSTATUS(status), ns, usage.ru_minflt, usage.ru_majflt);
}

int main(int argc, char **argv) {
    if (argc < 2 || access("missing", F_OK) == 0 || errno != ENOENT)
        return 2;
    cpu_set_t cpus;
    check(sched_getaffinity(0, sizeof cpus, &cpus), "affinity");
    int cpu = 0;
    while (!CPU_ISSET(cpu, &cpus))
        ++cpu;
    CPU_ZERO(&cpus);
    CPU_SET(cpu, &cpus);
    check(sched_setaffinity(0, sizeof cpus, &cpus), "pin");
    reserve();
    FILE *out = fdopen(fcntl(1, F_DUPFD_CLOEXEC, 3), "w");
    if (!out)
        return 1;
    int fd = open("/dev/null", O_RDWR | O_CLOEXEC);
    check(fd, "open");
    check(dup2(fd, 0), "stdin");
    check(dup2(fd, 1), "stdout");
    fprintf(out, "dir,round,program,command,exit,ns,minor,major\n");
    for (int round = 0; round <= 200; ++round) {
        for (size_t i = 0; i < sizeof lines / sizeof *lines; ++i) {
            for (int j = 0; j < argc - 1; ++j) {
                int dir = 1 + (j + round) % (argc - 1);
                if ((size_t)snprintf(path, sizeof path, "%s/%s", argv[dir], lines[i].args[0]) >= sizeof path)
                    return 2;
                run(out, round, dir, &lines[i]);
            }
        }
        if (fflush(out) == EOF || ferror(out)) {
            fputs("cannot write the samples\n", stderr);
            return 1;
        }
    }
    return fclose(out) != 0;
}
