/* seq_setunseen.c -- add/delete all messages which have the SELECT_UNSEEN
 *                 -- bit set to/from the Unseen-Sequence
 *
 * This code is Copyright (c) 2002, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

#include "h/mh.h"
#include "seq_setunseen.h"
#include "context_find.h"
#include "brkstring.h"
#include "seq_getnum.h"
#include "seq_del.h"
#include "seq_add.h"
#include "utils.h"
#include "globals.h"

/*
 * We scan through the folder and act upon all messages
 * that are marked with the SELECT_UNSEEN bit.
 *
 * If seen == 1, delete messages from unseen sequence.
 * If seen == 0, add messages to unseen sequence.
 */

void
seq_setunseen (struct msgs *const mp, const int seen)
{
    /*
     * Get the list of sequences for Unseen-Sequence
     * and split them.
     */
    const char*const maybe_unseen_sequences = context_find (usequence);
    if (maybe_unseen_sequences == NULL)
        return;
    char *const unseen_sequences = mh_xstrdup(maybe_unseen_sequences);
    char *const *broken = brkstring (unseen_sequences, " ", "\n");
    if (broken == NULL || *broken == NULL) {
        free (unseen_sequences);
        return;
    }

    /*
     * Now add/delete each message which has the SELECT_UNSEEN
     * bit set to/from each of these sequences.
     */
    for (; *broken; broken++) {
	if (seen) {
	    /* make sure sequence exists first */
	    if (seq_getnum(mp, *broken) != -1)
		for (int msgnum = mp->lowsel; msgnum <= mp->hghsel; msgnum++)
		    if (is_unseen (mp, msgnum))
			seq_delmsg (mp, *broken, msgnum);
	} else {
	    for (int msgnum = mp->lowmsg; msgnum <= mp->hghmsg; msgnum++)
		if (is_unseen (mp, msgnum))
		    seq_addmsg (mp, *broken, msgnum, -1, 0);
	}
    }

    free (unseen_sequences);
}
