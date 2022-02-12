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

#include "h/folder_manager_protocol.h"
#include "sbr/utils.h"
#include "sbr/error.h"
#include "sbr/getcpy.h"
#include "sbr/trimcpy.h"
#include "sbr/m_getfld.h"

// TODO replace with calling the Rust protocol implementation.

bool
mh_folder_manager_protocol_read_message(svector_t message, mh_folder_manager_protocol_read_message_t *const rms)
{
    size_t len = 0, bytes_read = 0;
    for (;;) {
	int size = sizeof rms->value_buf;
	int state = m_getfld2(&rms->getfld_ctx, rms->name, rms->value_buf, &size);
	switch (state) {
	case FLD:
	case FLDPLUS: {
	    char *value, *trimmed;
	    if (state == FLD) {
		value = trimcpy(rms->value_buf);
	    } else {
		char *tmp = getcpy(rms->value_buf);
		while (state == FLDPLUS) {
		    size = sizeof rms->value_buf;
		    state = m_getfld2(&rms->getfld_ctx, rms->name, rms->value_buf, &size);
		    tmp = add(rms->value_buf, tmp);
		}
		value = trimcpy(tmp);
		free(tmp);
	    }
	    bytes_read += size;
	    trimmed = trimcpy(rms->name);

	    if (strcmp(trimmed, "len") == 0) {
		if (len > 0) {
		    /* m_getfld2 already spews to stderr so why not. */
		    fprintf(stderr, "len component repeated\n");
		    return false;
		}
		errno = 0;
		len = strtol(value, NULL, 10);
		if (errno != 0) {
		    /* m_getfld2 already spews to stderr so why not. */
		    perror("len");
		    return false;
		}
		if (len == 0) {
		    /* m_getfld2 already spews to stderr so why not. */
		    fprintf(stderr, "len component repeated\n");
		    return false;
		}
	    }

	    if (len == 0) {
		/* m_getfld2 already spews to stderr so why not. */
		fprintf(stderr, "len must be first not %s:%s\n", trimmed, value);
		return false;
	    }

	    svector_push_back(message, trimmed);
	    svector_push_back(message, value);

	    if (bytes_read > len) {
		/* m_getfld2 already spews to stderr so why not. */
		fprintf(stderr, "we read %zu instead of %zu\n", bytes_read, len);
		return false;
	    }
	    if (bytes_read == len) {
		return true;
	    }
	    break;
	}

	case BODY:
	    fprintf(stderr, "should never see body: %s\n", rms->value_buf);
	    return false;

	case FILEEOF:
	    fputs("folder manager closed the connection prematurely\n", stderr);
	    return false;

	default:
	    die("unexpected m_getfld2 state %d\n", state);
	}
    }
    die("UNREACHABLE");
}

typedef struct {
    char b[16];
    size_t len;
} len_buf_t;
static len_buf_t
compute_len(size_t const partial_len)
{
    len_buf_t len_buf;
    *len_buf.b = 0;
    size_t len_len = 1;
    for (;;) {
	sprintf(len_buf.b, "%zu", partial_len + len_len);
	size_t const new_len_len = strlen(len_buf.b);
	if (new_len_len == len_len)
	    break;
	len_len = new_len_len;
    }
    len_buf.len = len_len;
    return len_buf;
}

bool
mh_folder_manager_protocol_write_message(int const fd, char const *const message, size_t const partial_len)
{
    len_buf_t const len_buf = compute_len(partial_len + 5);

    if (write(fd, "len:", sizeof "len:" - 1) != sizeof "len:" - 1) {
	perror("TODO write");
	return false;
    }
    if (write(fd, len_buf.b, len_buf.len) != (ssize_t)len_buf.len) {
	perror("TODO write");
	return false;
    }
    if (write(fd, "\n", sizeof "\n" - 1) != sizeof "\n" - 1) {
	perror("TODO write");
	return false;
    }
    if (write(fd, message, partial_len) != (ssize_t)partial_len) {
	perror("TODO write");
	return false;
    }

    return true;
}

void
free_svector_and_elements(svector_t *svector)
{
    size_t i;
    if (*svector == NULL) return;
    size_t const len = svector_size(*svector);
    for (i = 0; i < len; i++) {
	free(svector_at(*svector, i));
    }
    svector_free(*svector);
    *svector = NULL;
}
