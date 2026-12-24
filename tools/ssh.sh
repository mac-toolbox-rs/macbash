#!/bin/bash
# ssh.sh FOLDER [ssh's options] [COMMAND]: logs in to the Mac OS 9 that tools/run.py started from FOLDER's disks.
# Without a command it is a prompt. MAC_PORT names another port than 2222.
[ -f "$1/ssh/config" ] || { sed -n 2,3p "$0"; exit 2; }
folder=$(cd "$1" && pwd); shift
options=(); while [ $# -gt 0 ] && [ "${1#-}" != "$1" ]; do
  options+=("$1"); case $1 in -o|-O|-S|-e|-E|-l) options+=("$2"); shift;; esac; shift
done
exec ssh -F "$folder/ssh/config" ${MAC_PORT:+-p "$MAC_PORT"} "${options[@]}" mac "$@"
