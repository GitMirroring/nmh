/*
 * This code is Copyright (c) 2022, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
*/

typedef struct mh_managed_folders mh_managed_folders;

typedef struct mh_managed_folder mh_managed_folder;

// TODO separate .h / .c file for mh_folder_manager_*?
typedef struct mh_folder_manager_client mh_folder_manager_client;
typedef struct mh_folder_manager_inc_context mh_folder_manager_inc_context;

/*
 * On error, return false and set an error in mmfs; mmfs is always allocated.
 */
bool
mh_managed_folders_open(mh_managed_folders **mmfs);

/*
 * Return null-terminated error message after some function indicated an error.
 *
 * Never returns NULL, but must not be called if an error was not indicated.
 * Return value must be freed ONLY via mh_managed_folders_free.
 */
char const *
mh_managed_folders_get_err_string(mh_managed_folders *);

char const *
mh_managed_folder_get_err_string(mh_managed_folder *);

/*
 * Return managed folder information if folder is managed, else NULL.
 */
mh_managed_folder *
mh_managed_folder_lookup(mh_managed_folders const *mmfs, char const *name, size_t name_len);

char const *
mh_managed_folder_manager_path(mh_managed_folder const *mmf);

char const *
mh_managed_folder_socket_path(mh_managed_folder const *mmf);

void
mh_managed_folders_free(mh_managed_folders *mmfs);

char const *
mh_managed_folder_name(mh_managed_folder const *mmf);

mh_folder_manager_client *
mh_folder_manager_connect(mh_managed_folder *);

bool
mh_folder_manager_close(mh_folder_manager_client *mfmc);

int
mh_folder_manager_create_draft(
    mh_folder_manager_client *mfmc,
    char const *draft_folder);

bool
mh_folder_manager_make_folder(
    mh_folder_manager_client *mfmc,
    char const *folder);

bool
mh_folder_manager_update_draft(
    mh_folder_manager_client *mfmc,
    char const *draft_folder,
    int msgnum);

/*
 * Returns NULL on error.
 */
mh_folder_manager_inc_context *
mh_folder_manager_inc(mh_folder_manager_client *mfmc, char const *folder);

bool
mh_folder_manager_folder_read(mh_folder_manager_client *mfmc, char const *dfolder);

bool
mh_folder_manager_refile_move(
    mh_folder_manager_client *mfmc,
    char const *src_folder,
    struct msgs_array msgs,
    char const *dst_folder);

bool
mh_folder_manager_refile_file(
    mh_folder_manager_client *mfmc,
    char const *src_file,
    char const *dst_folder);

typedef struct {
    bool done;
    char *folder;
    int msg;
    bool unseen;
} mh_managed_folder_inc_page;

/*
 * Return NULL on error.
 */
mh_managed_folder_inc_page *
mh_folder_manager_inc_next(mh_folder_manager_inc_context *mfinc);

/* Ask folder manager to pick messages specified by `msgs`.
 *
 * Folder manager writes picked messages into the special sequence 'all'.
 *
 * Ask the folder manager to set the unseen sequence if `need_unseen` is 1 and to delete it if 0.
 * Any value other than 0 or 1 is an error.
 */
bool
mh_folder_manager_pick(mh_folder_manager_client *mfmc, char const *folder, struct msgs_array msgs, int need_unseen);

bool
mh_folder_manager_rmf(mh_folder_manager_client *mfmc, char const *folder);

bool
mh_folder_manager_rmm(mh_folder_manager_client *mfmc, char const *folder, struct msgs_array msgs);

bool
mh_folder_manager_mark_add(
    mh_folder_manager_client *mfmc,
    char const *folder,
    struct msgs_array msgs,
    struct svector const *sequences);

bool
mh_folder_manager_mark_del(
    mh_folder_manager_client *mfmc,
    char const *folder,
    struct msgs_array msgs,
    struct svector const *sequences);

bool
mh_folder_manager_mark_replace(
    mh_folder_manager_client *mfmc,
    char const *folder,
    struct msgs_array msgs,
    struct svector const *sequences);

void
mh_managed_folder_set_err(mh_managed_folder *mmf, char const *error_message);
