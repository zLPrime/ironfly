#!/bin/bash
# suites.sh <repo> <label> <suite>...: runs each in turn, keeps output and time.
cd "$1"; L=$2; shift 2; O=$(dirname "$0")/out
for s in "$@"; do n=$(echo $s | sed 's/\.cs//; s#/#_#g'); t=$(date +%s)
dotnet run $s > $O/$L-$n.txt 2> $O/$L-$n.err; c=$?
echo "$L $s exit $c, $(( $(date +%s)-t )) s: $(grep -E '^[0-9]+ (files|questions)' $O/$L-$n.txt | tail -1)" | tee -a $O/times.txt; done
