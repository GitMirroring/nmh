/*
 * hash.c -- Basic hash table implementation
 *
 * This code is Copyright (c) 2019, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

#include "h/mh.h"
#include "h/utils.h"

#include "hash.h"

#define MINIMUM_TABLE_SIZE_P2	4	/* Smallest hash table size (16) */

struct _bucket {
    void		*hb_key;	/* Key entry */
    void		*hb_val;	/* Value entry */
    struct _bucket	*hb_next;	/* Next entry for this bucket */
};

struct _mh_hash {
    unsigned int	size;		/* Hash table size (# of buckets) */
    unsigned int	shift;		/* Bits to shift for buckets */
    unsigned int	mask;		/* Bitmask for buckets */
    unsigned int	count;		/* Number of entries */
    unsigned int	flags;		/* Hash table flags */
    double		fill_max;	/* Maximum fill percentage */
    double		fill_min;	/* Minimum fill percentage */
    struct _bucket 	**buckets;	/* Hash bucket array */
};

static void nearest_p2(unsigned int, unsigned int *, unsigned int *,
		       unsigned int *);

/*
 * Create a hash table.
 */

mh_hash
mh_hash_create(size_t size, unsigned int flags)
{
    mh_hash hash = mh_xmalloc(sizeof(struct _mh_hash));

    nearest_p2(size, &hash->size, &hash->shift, &hash->mask);
    hash->count = 0;
    hash->flags = flags;
    hash->fill_max = 0.75;
    hash->fill_min = 0.25;

    /*
     * Allocate buckets based on size.
     */

    if (hash->size > 0)
	hash->buckets = mh_xmalloc(sizeof(struct _buckets *) * hash->size);
    else
	hash->buckets = NULL;

    return hash;
}

/*
 * Calculate the nearest power-of-two, shift factor, and mask for a
 * particular hash table size
 */

static void
nearest_p2(unsigned int size, unsigned int *outsize, unsigned int *shift,
	   unsigned int *mask)
{
    unsigned int sfactor = 0;

    while (size > 0) {
	size >>= 1;
	sfactor++;
    }

    /*
     * Assume a minimum hash table size
     */

   if (sfactor <= MINIMUM_TABLE_SIZE_P2)
	sfactor = MINIMUM_TABLE_SIZE_P2;

    *outsize = sfactor ? 1 << sfactor : 0;
    *mask = *outsize - 1;
    *shift = sfactor;
}

/*
 * Add an entry to the hash table.
 *
 * Arguments:
 *
 * hash		- Hash table handle
 * key		- Pointer to key data
 * keylen	- Length of key data
 * value	- Pointer to value data
 * valuelen	- Length of value data
 * 
 * Returns true if insertion was successful, false if a duplicate was found
 * and HASH_NODUPS was set.
 */

bool mh_hash_add(mh_hash hash, void *key, size_t keylen, void *value,
		 size_t valuelen);

/*
 * Add an entry to the hash table, but the key and value are C strings
 *
 * Arguments:
 *
 * hash		- Hash table handle
 * key		- C string consisting of key data (must not be NULL)
 * value	- C string consisting of value data (may be NULL)
 *
 * See mh_hash_add() for return values.
 */

bool mh_hash_add_str(mh_hash hash, char *key, char *value);

/*
 * Delete an entry from the hash table.  Will free key and value memory
 * unless HASH_NOFREE was set at creation time.
 *
 * Arguments:
 *
 * hash		- Hash table handle
 * key		- Key to delete
 * keylen	- Length of key
 *
 * Will return true if entry was deleted successfully, false if it could
 * not be found.
 */

bool mh_hash_delete(mh_hash hash, const void *key, size_t keylen);

/*
 * Delete an entry from the hash table.  This function is identical to
 * mh_hash_delete() except it takes a C string as the key.
 */

bool mh_hash_delete_str(mh_hash hash, const char *key);

/*
 * Check for the existence of a key in the hash table
 *
 * Arguments:
 *
 * hash		- Hash table handle
 * key		- Key to search for
 * keylen	- Length of key
 *
 * Return true or false depending if the key exists in the hash table
 */

bool mh_hash_exists(mh_hash hash, void *key, size_t keylen) PURE;

/*
 * Check for the existence of a key in the hash table, using a C string.
 *
 * Arguments:
 *
 * hash		- Hash table handle
 * key		- C string of key to search for
 *
 * Returns true or false depending if key exists in hash table.
 */

bool mh_hash_exists_str(mh_hash hash, const char *key) PURE;

/*
 * Free the hash table and all associated memory.  Will free key and value
 * memory unless HASH_NOFREE was set at table creation time.
 *
 * Arguments:
 *
 * hash		- Hash table handle
 */

void mh_hash_free(mh_hash);
