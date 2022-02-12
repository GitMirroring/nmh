/* seq_setprev.c -- set the Previous-Sequence
 *
 * This code is Copyright (c) 2002, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

#include "h/mh.h"
#include "seq_setprev.h"
#include "context_find.h"
#include "brkstring.h"
#include "seq_add.h"
#include "utils.h"
#include "globals.h"

/*
 * Add all the messages currently SELECTED to
 * the Previous-Sequence.  This way, when the next
 * command is given, there is a convenient way to
 * selected all the messages used in the previous
 * command.
 */

void
seq_setprev (struct msgs *const mp)
{
    /*
     * Get the list of sequences for Previous-Sequence
     * and split them.
     */
    const char *const maybe_previous_sequences = context_find(psequence);
    if (maybe_previous_sequences == NULL)
        return;
    char *const previous_sequences = mh_xstrdup(maybe_previous_sequences);
    char *const *broken = brkstring(previous_sequences, " ", "\n");
    if (broken == NULL || *broken == NULL) {
        free(previous_sequences);
        return;
    }

    /* Now add all SELECTED messages to each sequence */
    for (; *broken; broken++)
	seq_addsel (mp, *broken, -1, 1);

    free (previous_sequences);
}
