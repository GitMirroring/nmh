/* fakeinetd - a simple inetd-alike (more like tcpserver-alike) for tests
 *
 * This code is Copyright (c) 2022, by the authors of nmh.  See the
 * COPYRIGHT file in the root directory of the nmh distribution for
 * complete copyright information.
 *
 * fakeinetd listens for TCP connections to a system-assigned port on 127.0.0.1,
 * handing accepted connections to a child process for processing.  The first
 * argument to fakeinetd is the name of the handler program to run and all other
 * arguments are passed to it.  Its standard input and output will be the
 * accepted socket with standard error inherited.
 *
 * If fakeinetd is able to begin accepting connections, it forks itself into
 * the background, prints a single line to its standard output, then closes
 * its standard output.
 *
 * That single line consists of the PID, a space, and the listening port.
 */

// TODO duplicated from server.c
//  Why not take the listening code out of fake*.c and run under this?

#include <sys/types.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <unistd.h>

int
main(int argc, char *argv[])
{
    (void)argc;
    if (close(0) < 0) {
	perror("close(0)");
	return 1;
    }

    // We're not interested in children; ignore this to avoid zombies.
    signal(SIGCHLD, SIG_IGN);

    int const listening = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if (listening < 0) {
	perror("socket");
	return 1;
    }

    {
	struct sockaddr_in sin = { 0 };
	int status = inet_pton(AF_INET, "127.0.0.1", &(sin.sin_addr));
	switch (status) {
	case 1:
	    break;
	case -1:
	    perror("inet_pton(127.0.0.1)");
	    return 1;
	case 0:
	    fputs("inet_pton rejected hard-coded 127.0.0.1?!\n", stderr);
	    return 1;
	default:
	    fprintf(stderr, "inet_pton(127.0.0.1) nonstandard return %d\n", status);
	    return 1;
	}
	sin.sin_family = AF_INET;
	if (bind(listening, (struct sockaddr *)&sin, sizeof sin) < 0) {
	    perror("bind");
	    return 1;
	}
    }

    if (listen(listening, SOMAXCONN) < 0) {
	perror("listen");
	return 1;
    }

    setsid();
    switch (fork()) {
    case -1:
	perror("fork");
	return 1;
    case 0:
	break;
    default:
	return 0;
    }

    {
	struct sockaddr_in sin = { 0 };
	socklen_t slen = sizeof sin;
	if (getsockname(listening, (struct sockaddr *)&sin, &slen) < 0) {
	    perror("getsockname");
	    return 1;
	}
	if (printf("%llu %llu\n", (unsigned long long)getpid(), (unsigned long long)ntohs(sin.sin_port)) < 0) {
	    perror("printf");
	    return 1;
	}
	if (fclose(stdout) != 0) {
	    perror("fclose(1)");
	    return 1;
	}
    }

    argv++;
    for (;;) {
	int const connected = accept(listening, NULL, NULL);
	if (connected < 0) {
	    if (errno == EINTR)
		continue;
	    perror("accept");
	    return 1;
	}
	switch (fork()) {
	case -1:
	    perror("fork");
	    return 1;
	case 0:
	    if (dup2(connected, 0) < 0 || dup2(connected, 1) < 0) {
		perror("dup2");
		return 1;
	    }
	    if (execvp(argv[0], argv) < 0) {
		perror("execvp");
		return 1;
	    }
	default:
	    if (close(connected) < 0) {
		perror("close");
		return 1;
	    }
	}
    }
}
