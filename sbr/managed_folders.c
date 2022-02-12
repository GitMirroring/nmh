/* managed_folders.c
 *
 * This code is Copyright (c) 2022, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

#include "h/mh.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sbr/utils.h"
#include "sbr/arglist.h"
#include "sbr/concat.h"
#include "sbr/context_find.h"
#include "sbr/error.h"
#include "h/managed_folders.h"

#if EXPERIMENTAL_IMAP

struct mh_managed_folders {
    int status;
    const char *error_message;

    int count;
    char **names;
    mh_managed_folder **folders;
};

struct mh_managed_folder {
    char const *name;
    size_t name_len;
    char *manager_path;
    char *socket_path;
    mh_managed_folders *mmfs;
};

void
mh_managed_folder_set_err(mh_managed_folder *const mmf, const char *const error_message)
{
    if (error_message == NULL)
	die("mh_managed_folder_set_err called with NULL error message");
    mmf->mmfs->status = NOTOK;
    mmf->mmfs->error_message = error_message;
}

bool
mh_managed_folders_open(mh_managed_folders **const result)
{
    mh_managed_folders *mmfs;
    NEW(mmfs);
    *result = mmfs;

    char *const managed_folders = context_find("Managed-Folders");
    if (managed_folders == NULL) {
	mmfs->count = 0;
    } else {
	// TODO argsplit is a poor choice here
	char *unused;
	mmfs->names = argsplit(managed_folders, &unused, &(mmfs->count));
	mmfs->folders = mh_xmalloc(mmfs->count * sizeof *mmfs->folders);
	for (int i = 0; i < mmfs->count; i++) {
	    NEW(mmfs->folders[i]);
	    mmfs->folders[i]->name_len = strlen(mmfs->names[i]);
	    char *key = concat(mmfs->names[i], "-manager", NULL);
	    // TODO free these
	    mmfs->folders[i]->name = mmfs->names[i];
	    mmfs->folders[i]->manager_path= context_find(key);
	    if (mmfs->folders[i]->manager_path == NULL) {
		die("%s is marked as managed but %s-manager is not set in profile", mmfs->names[i], mmfs->names[i]);
		return false;	/* unreachable */
	    }
	    free(key);
	    key = concat(mmfs->names[i], "-socket", NULL);
	    mmfs->folders[i]->socket_path= context_find(key);
	    if (mmfs->folders[i]->socket_path == NULL) {
		die("%s is marked as managed but %s-socket is not set in profile", mmfs->names[i], mmfs->names[i]);
		return false;	/* unreachable */
	    }
	    free(key);
	    mmfs->folders[i]->mmfs = mmfs;
	}
	free(unused);
    }

    mmfs->status = OK;
    mmfs->error_message = NULL;
    return true;
}

char const *
mh_managed_folders_get_err_string(mh_managed_folders *const mmfs)
{
    if (mmfs->status == OK) {
	return "mh_managed_folders_get_err_string called without error";
    }
    if (mmfs->error_message == NULL) {
	return "TODO mh_managed_folders_get_err_string require non-OK and error_message";
    }
    return mmfs->error_message;
}

char const *
mh_managed_folder_get_err_string(mh_managed_folder *const mmf)
{
    return mh_managed_folders_get_err_string(mmf->mmfs);
}

mh_managed_folder *
mh_managed_folder_lookup(
    mh_managed_folders const *const mmfs, char const *const name, size_t const name_len)
{
    for (int i = 0; i < mmfs->count; i++) {
	mh_managed_folder *const folder = mmfs->folders[i];
	if (folder->name_len <= name_len
	    && strncmp(mmfs->names[i], name, folder->name_len) == 0
	    && (folder->name_len == name_len
		|| name[folder->name_len] == '/')) {
	    return folder;
	}
    }
    return NULL;
}

char const *
mh_managed_folder_manager_path(const mh_managed_folder *mmf)
{
    return mmf->manager_path;
}

char const *
mh_managed_folder_socket_path(const mh_managed_folder *mmf)
{
    return mmf->socket_path;
}

void
mh_managed_folders_free(mh_managed_folders *const mmfs)
{
    int i;
    for (i = 0; i < mmfs->count; i++) {
	free(mmfs->names[i]);
	free(mmfs->folders[i]);
    }
    free(mmfs->names);
    free(mmfs->folders);
    free(mmfs);
}

char const *
mh_managed_folder_name(mh_managed_folder const *mmf)
{
    return mmf->name;
}

#else

bool
mh_managed_folders_open(mh_managed_folders **const result)
{
    NMH_UNUSED(result);
    return true;
}

mh_managed_folder *
mh_managed_folder_lookup(
    mh_managed_folders const *const mmfs, char const *const name, size_t const name_len)
{
    NMH_UNUSED(mmfs);
    NMH_UNUSED(name);
    NMH_UNUSED(name_len);
    return NULL;
}

char const *
mh_managed_folders_get_err_string(mh_managed_folders *const mmfs)
{
    NMH_UNUSED(mmfs);
    die("folder manager support disabled");
}

char const *
mh_managed_folder_get_err_string(mh_managed_folder *const mmf)
{
    NMH_UNUSED(mmf);
    die("folder manager support disabled");
}

#endif
