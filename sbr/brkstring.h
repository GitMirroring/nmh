/* brkstring.h -- (destructively) split a string into
 *             -- an array of substrings
 *
 * This code is Copyright (c) 2017, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information. */

/* Break up str on characters in brksep, terminated by brkterm.
 * Each character in str that exists in brksep is replaced with a null byte.
 * Processing stops at the first character in str that exists in brkterm.
 * Directly mutates str.
 * Returns pointer to PRIVATE, static array of pointers into str.  Do not free! */
char **brkstring(char *str, char *brksep, char *brkterm) NONNULL(1);
