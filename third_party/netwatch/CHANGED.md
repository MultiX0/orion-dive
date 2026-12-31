# What is different from netwatch 0.20.3

This is a copy of [netwatch](https://github.com/n0-computer/net-tools) 0.20.3 by the n0 team, licensed under MIT or Apache-2.0, with one change in `src/interfaces/linux.rs`.

To find the default route on Android the original starts the program `/system/bin/ip` and waits for its end without a limit. A child that hangs between `fork` and `exec` then keeps
the endpoint from starting, and the app stays "not online" until it is closed. Our copy asks the system for the way instead: it connects a datagram socket, which sends nothing, and
looks for the interface that has the address of the socket.

The build file leaves out what only the tests of the original need. Take this folder out again (and the line in `[patch.crates-io]`) when a newer release does not start a program.
