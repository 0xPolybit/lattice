#!/usr/bin/env node
'use strict';

// The `lattice` command: the Rust command line, run in this process with the arguments after the program name.
const { runCli } = require('../index.js');

process.exitCode = runCli(process.argv.slice(2));
