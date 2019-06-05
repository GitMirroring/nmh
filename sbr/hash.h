/* hash.h -- Basic hash functions
 *
 * This code is Copyright (c) 2019, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 */

typedef struct _mh_hash *mh_hash;

/*
 * Create a hash table.
 *
 * Arguments:
 *
 * size		- Initial table size.  May grow or shrink depending
 *		  on the number of entries.  If it is zero, a default
 *		  table size will be chosen.
 * flags	- A set of bit flags, which can consist of the following:
 *
 *		  HASH_COPY - Copy keys and values upon entry insertion
 *		  HASH_NOFREE - Do not free keys & values when table is free()d.
 *		  HASH_NODUPS - Instead of allowing duplicates, return error
 *
 * Returns a mh_hash.
 */

#define HASH_COPY		0x0001
#define HASH_NOFREE		0x0002
#define HASH_NODUPS		0x0004

mh_hash mh_hash_create(size_t size, unsigned int flags);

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
