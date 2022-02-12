/*
 * This code is Copyright (c) 2022, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

// TODO opaque (or just replace with the rust implementation)
typedef struct {
    char name[NAMESZ], value_buf[BUFSIZ];
    m_getfld_state_t getfld_ctx;
} mh_folder_manager_protocol_read_message_t;

bool
mh_folder_manager_protocol_read_message(svector_t, mh_folder_manager_protocol_read_message_t *);

bool
mh_folder_manager_protocol_write_message(int fd, char const *message, size_t partial_len);

/* TODO out of place */
void
free_svector_and_elements(svector_t *);
