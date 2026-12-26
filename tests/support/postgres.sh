#!/bin/sh
set -eu

action=$1
cd "$2"
shift 2

stop() {
    if [ -s pg/postmaster.pid ]; then
        pg_ctl -D pg -m fast -w stop
    fi
}

case "$action" in
    start)
        server_options=$1
        shift
        initdb -D pg --no-locale -A trust "$@"
        if ! pg_ctl -D pg -o "$server_options" -l pg.log -w start; then
            stop >&2
            cat pg.log >&2
            exit 1
        fi
        ;;
    stop)
        stop
        ;;
    *)
        printf 'Unknown PostgreSQL test action: %s\n' "$action" >&2
        exit 2
        ;;
esac
