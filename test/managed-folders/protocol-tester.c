/*
 * This code is Copyright (c) 2022, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

#include "h/mh.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include "h/folder_manager_protocol.h"
#include "sbr/m_getfld.h"

static int
run_message_len(char const *const *const argv)
{
    // goto out to return this status and free these allocations
    char *msg = NULL;
    int status = 1;

    errno = 0;
    size_t const size = strtol(*argv, NULL, 10);
    if (errno != 0) {
        perror(*argv);
        goto out;
    }

    msg = malloc(size);
    if (read(0, msg, size) != (ssize_t)size) {
        fprintf(stderr, "failed to read %ld bytes from stdin\n", size);
        goto out;
    }

    status = mh_folder_manager_protocol_write_message(1, msg, size) ? 0 : 1;

  out:
    free(msg);
    return status;
}

static int
run_read_message(char const *const *argv)
{
    long size = 0, message_count = 0;
    for (; *argv != NULL; argv++) {
        if (strcmp(*argv, "-initial-vector-size") == 0) {
            if (size > 0) {
                fputs("1 protocol-tester -initial-vector-size N -message-count N\n", stderr);
                return 1;
            }
            errno = 0;
            size = strtol(*(++argv), NULL, 10);
            if (errno != 0) {
                perror(*argv);
                return 1;
            }
        } else if (strcmp(*argv, "-message-count") == 0) {
            if (message_count > 0) {
                fputs("2 protocol-tester -initial-vector-size N -message-count N\n", stderr);
                return 1;
            }
            errno = 0;
            message_count = strtol(*(++argv), NULL, 10);
            if (errno != 0) {
                perror(*argv);
                return 1;
            }
        } else {
            fprintf(stderr, "what is this %s\n", *argv);
            fputs("3 protocol-tester -initial-vector-size N -message-count N\n", stderr);
            return 1;
        }
    }
    if (size < 1 || message_count < 1) {
        fputs("4 protocol-tester -initial-vector-size N -message-count N\n", stderr);
        return 1;
    }

    mh_folder_manager_protocol_read_message_t state;
    state.getfld_ctx = m_getfld_state_init(stdin);

    svector_t message = NULL;
    for (int i = 0; i < message_count; i++) {
        free_svector_and_elements(&message);
        message = svector_create(size);
        if (!mh_folder_manager_protocol_read_message(message, &state)) {
            printf("msg%d size=%zu mh_folder_manager_protocol_read_message failed\n", i, svector_size(message));
            return 2;
        }
        printf("msg%d size=%zu\n", i, svector_size(message));
        for (size_t j = 0; j < svector_size(message); j++) {
            char *name = svector_at(message, j++);
            char *value = svector_at(message, j);
            printf("%s = %s\n", name, value);
        }
    }

    m_getfld_state_destroy(&state.getfld_ctx);

    return 0;
}

int
main(int const argc, char const *const *const argv)
{
    if (argc < 2) {
        fputs("too few arguments\n", stderr);
        return 1;
    }
    if (strcmp(argv[1], "message-len") == 0) {
        return run_message_len(argv + 2);
    }
    if (strcmp(argv[1], "read-message") == 0) {
        return run_read_message(argv + 2);
    }
    fprintf(stderr, "unknown imap/protocol-tester command %s\n", argv[1]);
    return 1;
}
