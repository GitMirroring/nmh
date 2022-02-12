/* folder.h -- mh_folder and associated operations..
 *
 * This code is Copyright (c) 2022, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 *
 * TODO - Replace most (all?) direct use of folder_read, m_convert, etc. with
 * common operations.  To start with, move each command's own version in here.
 * Once they're all factored out, we can factor out commonalities and reduce to
 * the smallest set of common operations.
 *
 * Operations are:
 * - Open
 * - Read
 * - Select
 * - ???
 * - Close
 */

typedef struct mh_folder mh_folder;

bool
mh_folder_open(mh_folder **result, char const *name, mh_managed_folders *mmfs);

char const *
mh_folder_get_err_string(mh_folder const *mhf);

void
mh_folder_close(mh_folder *mhf);

/* TODO Factor just a few common message selection routines out of all these
 * after message selection has been factored out of all uip programs. */

// TODO Do we need to chdir?
struct msgs const *
mh_folder_select_and_chdir_for_scan(mh_folder *mhf, struct msgs_array msgs);
bool
mh_folder_message_is_unseen_for_scan(mh_folder *mhf, int msgnum);

struct msgs const *
mh_folder_select_and_chdir_for_send(mh_folder *mhf, char *const *msgs, size_t msg_count);

struct msgs const *
mh_folder_select_and_chdir_and_mark_seen(struct msgs_array *vec, mh_folder *mhf, struct msgs_array msgs);
