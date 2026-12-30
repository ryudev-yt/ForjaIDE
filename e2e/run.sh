#!/bin/bash
# un servidor limpio por ejecución, con copia propia del demo
D=$(mktemp -d); cp -r /tmp/demo/. $D/; export FORJA_DATA=$D/data FORJA_ENGINE=$D DEMO=$D PORT=$2
/home/user/forja/target/release/forja-devserver /home/user/forja/ui/dist $PORT > $D/srv.log 2>&1 & P=$!
sleep .4; timeout 100 node $1; R=$?; kill $P; exit $R
