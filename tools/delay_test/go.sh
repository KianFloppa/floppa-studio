#!/bin/bash
# go.sh name args...
N=$1; shift; export R=/home/claude/b/rundir/Debug LD_LIBRARY_PATH=/home/claude/b/rundir/Debug/lib PLOG=$N.pk
PORT=$((20000 + RANDOM % 20000)); rm -f $N.flv
ffmpeg -v error -listen 1 -i rtmp://127.0.0.1:$PORT/live/k -c copy -y $N.flv > $N.srv 2>&1 & S=$!
sleep 1; xvfb-run -a -s "-screen 0 640x480x24" timeout 200 ./t rtmp://127.0.0.1:$PORT/live "$@" > $N.log 2>&1; echo "exit $?"; sleep 1; kill $S 2>/dev/null; wait $S 2>/dev/null
cat $N.log $N.srv; python3 check.py $N.flv $N.pk
