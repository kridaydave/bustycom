#!/usr/bin/env bash
# The host name an arms artifact is filed under.
uname -n | sed 's/\..*//'
