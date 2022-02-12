/* folder_operations.c -- mh_folder and associated operations.
 *
 * This code is Copyright (c) 2022, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

#include "h/mh.h"

#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#include "sbr/done.h"
#include "sbr/brkstring.h"
#include "sbr/context_find.h"
#include "sbr/context_replace.h"
#include "sbr/context_save.h"
#include "sbr/error.h"
#include "sbr/folder_free.h"
#include "sbr/folder_read.h"
#include "sbr/globals.h"
#include "sbr/m_convert.h"
#include "sbr/m_maildir.h"
#include "sbr/m_name.h"
#include "sbr/seq_getnum.h"
#include "sbr/seq_save.h"
#include "sbr/seq_setcur.h"
#include "sbr/seq_setprev.h"
#include "sbr/seq_setunseen.h"
#include "sbr/utils.h"
#include "h/managed_folders.h"
#include "h/folder.h"

struct mh_folder {
    char *name, *path;
    struct msgs *mp;

    mh_managed_folder *mmf;

    // for scan
    int num_unseen_seq;
    ivector_t seqnum;
};

static mh_folder *
new_mhf()
{
    mh_folder *mhf;
    NEW(mhf);
    mhf->name = mhf->path = NULL;
    mhf->mp = NULL;
    mhf->seqnum = ivector_create (0);
    return mhf;
}

bool
mh_folder_open(mh_folder **const result, char const *const name, mh_managed_folders *const mmfs)
{
    mh_folder *const mhf = *result = new_mhf();
    mhf->name = mh_xstrdup(name);
    mhf->path = mh_xstrdup(m_maildir(mhf->name));

    mhf->mmf = mh_managed_folder_lookup(mmfs, name, strlen(name));

    return true;
}

char const *
mh_folder_get_err_string(const mh_folder *const mhf)
{
    if (mhf->mmf != NULL)
	return mh_managed_folder_get_err_string(mhf->mmf);
    adios(mhf->path, "mh_folder_get_err_string not implemented because everything just dies");
    return NULL;
}

void
mh_folder_close(mh_folder *const mhf)
{
    free(mhf->name);
    free(mhf->path);
    ivector_free(mhf->seqnum);
    folder_free(mhf->mp);

    free(mhf);
}

/* TODO Factor just a few common message selection routines out of all these
 * after message selection has been factored out of all uip programs. */

static void
load_unseen_sequences_for_scan(mh_folder *const mhf)
{
    /*
     * Get the sequence number for each sequence
     * specified by Unseen-Sequence
     */
    char const *const cp = context_find (usequence);
    if (cp != NULL && *cp != 0) {
	char *const dp = mh_xstrdup(cp);
	int i = 0;
	for (char *const *ap = brkstring (dp, " ", "\n"); ap && *ap; i++, ap++) {
	    ivector_push_back (mhf->seqnum, seq_getnum (mhf->mp, *ap));
	}
	mhf->num_unseen_seq = i;
	free(dp);
    }
}

struct msgs *
mh_managed_folder_read (char *, int);

static struct msgs *
managed_select(mh_folder *const mhf, struct msgs_array const msgs, int const need_unseen)
{
    mh_folder_manager_client *const mfmc = mh_folder_manager_connect(mhf->mmf);
    if (!mh_folder_manager_pick(mfmc, mhf->name, msgs, need_unseen))
	return NULL;
    if (!mh_folder_manager_close(mfmc))
	die("TODO mh_folder_manager_close");
    struct msgs *mp = mh_managed_folder_read(mhf->name, 1);
    if (mp == NULL)
	adios(mhf->name, "TODO mh_managed_folder_read");
    // See comments above mh_managed_folder_read for explanation.
    if (!m_convert(mp, "all")) {
	done(1);
    }
    return mp;
}

static struct msgs *
managed_select_and_mark_seen(mh_folder *const mhf, struct msgs_array const msgs)
{
    mh_folder_manager_client *const mfmc = mh_folder_manager_connect(mhf->mmf);
    svector_t sequences = svector_create (0);
    // TODO Unseen-Sequence
    svector_push_back(sequences, "unseen");
    bool ok = mh_folder_manager_mark_del(mfmc, mhf->name, msgs, sequences);
    svector_free(sequences);
    if (!ok)
	die("TODO mh_folder_manager_mark_del");
    if (!mh_folder_manager_close(mfmc))
	die("TODO mh_folder_manager_close");
    struct msgs *mp = mh_managed_folder_read(mhf->name, 1);
    if (mp == NULL)
	adios(mhf->name, "TODO mh_managed_folder_read");
    // See comments above mh_managed_folder_read for explanation.
    if (!m_convert(mp, "all")) {
	done(1);
    }
    return mp;
}

struct msgs const *
mh_folder_select_and_chdir_for_scan(mh_folder *const mhf, struct msgs_array const msgs)
{
    if (chdir (mhf->path) == NOTOK)
	adios (mhf->path, "unable to change directory to");

    if (mhf->mmf == NULL) {
	/* read folder and create message structure */
	if (!(mhf->mp = folder_read (mhf->name, 1)))
	    die("unable to read folder %s", mhf->name);

	/* check for empty folder */
	if (mhf->mp->nummsg == 0)
	    die("no messages in %s", mhf->name);

	/* parse all the message ranges/sequences and set SELECTED */
	for (int i = 0; i < msgs.size; i++) {
	    if (!m_convert (mhf->mp, msgs.msgs[i]))
		done(1);
	}
    } else {
	mhf->mp = managed_select(mhf, msgs, /* need_unseen */ 1);
	if (mhf->mp == NULL) {
	    return NULL;
	}
    }

    /* set the Previous-Sequence */
    seq_setprev (mhf->mp);

    /* update current folder	     */
    context_replace (pfolder, mhf->name);
    /* synchronize message sequences */
    seq_save (mhf->mp);
    /* save the context file	     */
    context_save ();

    // TODO Should be part of Open or Read?
    load_unseen_sequences_for_scan(mhf);

    return mhf->mp;
}

struct msgs const *
mh_folder_select_and_chdir_and_mark_seen(struct msgs_array *const vec, mh_folder *const mhf, struct msgs_array const msgs)
{
    if (chdir (mhf->path) == NOTOK)
	adios (mhf->path, "unable to change directory to");

    if (mhf->mmf == NULL) {
	/* read folder and create message structure */
	if (!(mhf->mp = folder_read (mhf->name, 1)))
	    die("unable to read folder %s", mhf->name);

	/* check for empty folder */
	if (mhf->mp->nummsg == 0)
	    die("no messages in %s", mhf->name);

	/* parse all the message ranges/sequences and set SELECTED */
	for (int i = 0; i < msgs.size; i++) {
	    if (!m_convert (mhf->mp, msgs.msgs[i]))
		done(1);
	}

	/*
	 * Set the SELECT_UNSEEN bit for all the SELECTED messages,
	 * since we will use that as a tag to know which messages
	 * to remove from the "unseen" sequence.
	 */
	for (int msgnum = mhf->mp->lowsel; msgnum <= mhf->mp->hghsel; msgnum++) {
	    if (is_selected(mhf->mp, msgnum))
		set_unseen (mhf->mp, msgnum);
	}

	seq_setprev (mhf->mp);	    /* set the Previous-Sequence */
	seq_setunseen (mhf->mp, 1); /* unset the Unseen-Sequence */

	// TODO Can we combine this with the previous loop?  Tests passed...
	for (int msgnum = mhf->mp->lowsel; msgnum <= mhf->mp->hghsel; msgnum++)
	    if (is_selected(mhf->mp, msgnum))
		app_msgarg(vec, mh_xstrdup(m_name (msgnum)));

	seq_setcur (mhf->mp, mhf->mp->hghsel);	    /* update current message  */
	seq_save (mhf->mp);			    /* synchronize sequences   */
    } else {
	mhf->mp = managed_select_and_mark_seen(mhf, msgs);
	for (int msgnum = mhf->mp->lowsel; msgnum <= mhf->mp->hghsel; msgnum++)
	    if (is_selected(mhf->mp, msgnum))
		app_msgarg(vec, mh_xstrdup(m_name (msgnum)));
	seq_setcur (mhf->mp, mhf->mp->hghsel);	    /* update current message  */
	seq_save (mhf->mp);			    /* synchronize sequences   */
    }

    return mhf->mp;
}

bool
mh_folder_message_is_unseen_for_scan(mh_folder *const mhf, int const msgnum)
{
    for (int i = 0; i < mhf->num_unseen_seq; i++) {
	if (in_sequence(mhf->mp, ivector_at (mhf->seqnum, i), msgnum)) {
	    return true;
	}
    }
    return false;
}

/* Mostly identical to scan version.  Why can't this use msgs_array? */
struct msgs const *
mh_folder_select_and_chdir_for_send(mh_folder *const mhf, char *const *const msgs, size_t const msg_count)
{
    if (chdir (mhf->path) == NOTOK)
	adios (mhf->path, "unable to change directory to");

    if (mhf->mmf != NULL) {
	// TODO Leaks msgs_array.msgs.	Have send own the msgs_array.
	struct msgs_array msgsa = { 0, 0, NULL };
	for (size_t i = 0; i < msg_count; i++) {
	    app_msgarg(&msgsa, msgs[i]);
	}
	return managed_select(mhf, msgsa, /* need_unseen */ 0);
    }

    /* read folder and create message structure */
    if (!(mhf->mp = folder_read (mhf->name, 1)))
	die("unable to read folder %s", mhf->name);

    /* check for empty folder */
    if (mhf->mp->nummsg == 0)
	die("no messages in %s", mhf->name);

    /* parse all the message ranges/sequences and set SELECTED */
    for (size_t i = 0; i < msg_count; i++) {
	if (!m_convert (mhf->mp, msgs[i]))
	    done(1);
    }
    /* set the Previous-Sequence */
    seq_setprev (mhf->mp);

    return mhf->mp;
}
