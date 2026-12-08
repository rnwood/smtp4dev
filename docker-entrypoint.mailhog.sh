#!/bin/sh
set -eu

warn() {
    printf 'smtp4dev MailHog compatibility: warning: %s\n' "$1" >&2
}

fail() {
    printf 'smtp4dev MailHog compatibility: error: %s\n' "$1" >&2
    exit 64
}

parse_bind_address() {
    address=$1
    case "$address" in
        \[*\]:*)
            bind_host=${address#\[}
            bind_port=${bind_host##*:}
            bind_host=${bind_host%]:*}
            ;;
        *:*)
            bind_host=${address%:*}
            bind_port=${address##*:}
            ;;
        *)
            fail "invalid bind address '$address'; expected host:port"
            ;;
    esac

    case "$bind_port" in
        ''|*[!0-9]*)
            fail "invalid port in bind address '$address'"
            ;;
    esac

    if [ "$bind_port" -gt 65535 ]; then
        fail "port in bind address '$address' exceeds 65535"
    fi

    if [ -z "$bind_host" ]; then
        fail "missing host in bind address '$address'"
    fi
}

if [ -n "${MH_UI_BIND_ADDR:-}" ] && [ -n "${MH_API_BIND_ADDR:-}" ] &&
    [ "$MH_UI_BIND_ADDR" != "$MH_API_BIND_ADDR" ]; then
    if [ -z "${SERVEROPTIONS__URLS:-}" ]; then
        fail "MH_UI_BIND_ADDR and MH_API_BIND_ADDR differ; smtp4dev serves its UI and API on one listener. Set them to the same address."
    else
        warn "SERVEROPTIONS__URLS is set, so MailHog UI/API bind addresses are ignored."
    fi
fi

http_bind_address=${MH_UI_BIND_ADDR:-${MH_API_BIND_ADDR:-}}
if [ -n "$http_bind_address" ] && [ -z "${SERVEROPTIONS__URLS:-}" ]; then
    parse_bind_address "$http_bind_address"
    case "$bind_host" in
        *:*) url_host="[$bind_host]" ;;
        *) url_host=$bind_host ;;
    esac
    SERVEROPTIONS__URLS="http://$url_host:$bind_port"
fi

if [ -n "${MH_SMTP_BIND_ADDR:-}" ]; then
    parse_bind_address "$MH_SMTP_BIND_ADDR"
    if [ -z "${SERVEROPTIONS__PORT:-}" ]; then
        SERVEROPTIONS__PORT=$bind_port
    else
        warn "SERVEROPTIONS__PORT is set, so the port in MH_SMTP_BIND_ADDR is ignored."
    fi

    if [ -z "${SERVEROPTIONS__BINDADDRESS:-}" ]; then
        case "$bind_host" in
            '*'|'0.0.0.0'|'::') ;;
            localhost) SERVEROPTIONS__BINDADDRESS=127.0.0.1 ;;
            *)
                SERVEROPTIONS__BINDADDRESS=$bind_host
                warn "the SMTP bind host also applies to smtp4dev's IMAP and POP3 listeners."
                ;;
        esac
    else
        warn "SERVEROPTIONS__BINDADDRESS is set, so the host in MH_SMTP_BIND_ADDR is ignored."
    fi
fi

if [ -n "${MH_HOSTNAME:-}" ] && [ -z "${SERVEROPTIONS__HOSTNAME:-}" ]; then
    SERVEROPTIONS__HOSTNAME=$MH_HOSTNAME
fi

if [ -n "${MH_UI_WEB_PATH:-}" ] && [ -z "${SERVEROPTIONS__BASEPATH:-}" ]; then
    web_path=$(printf '%s' "$MH_UI_WEB_PATH" | sed 's#^/*##; s#/*$##')
    if [ -n "$web_path" ]; then
        SERVEROPTIONS__BASEPATH="/$web_path/"
    fi
fi

case "${MH_STORAGE:-memory}" in
    memory)
        if [ "${SERVEROPTIONS__DATABASE+x}" != x ]; then
            SERVEROPTIONS__DATABASE=
        elif [ -n "$SERVEROPTIONS__DATABASE" ]; then
            warn "SERVEROPTIONS__DATABASE is set, so MH_STORAGE=memory is ignored."
        fi
        ;;
    '' ) ;;
    *)
        warn "MH_STORAGE='$MH_STORAGE' is not supported; smtp4dev uses SQLite. Set SERVEROPTIONS__DATABASE to choose its database path."
        ;;
esac

if [ -n "${MH_CORS_ORIGIN:-}" ]; then
    warn "MH_CORS_ORIGIN has no smtp4dev equivalent and is ignored."
fi

if [ -n "${MH_MAILDIR_PATH:-}" ]; then
    warn "MH_MAILDIR_PATH is not used; configure SERVEROPTIONS__DATABASE for smtp4dev's SQLite database."
fi

if [ -n "${MH_MONGO_COLLECTION:-}" ] || [ -n "${MH_MONGO_DB:-}" ] || [ -n "${MH_MONGO_URI:-}" ]; then
    warn "MH_MONGO_* storage settings are not supported; smtp4dev uses SQLite."
fi

if [ -n "${MH_OUTGOING_SMTP:-}" ]; then
    warn "MH_OUTGOING_SMTP has no direct smtp4dev equivalent and is ignored."
fi

if [ -n "${MH_AUTH_FILE:-}" ]; then
    warn "MH_AUTH_FILE has no direct smtp4dev equivalent; configure smtp4dev authentication separately."
fi

: "${SERVEROPTIONS__URLS:=http://*:8025}"
: "${SERVEROPTIONS__PORT:=1025}"
export SERVEROPTIONS__URLS SERVEROPTIONS__PORT

if [ "${SERVEROPTIONS__BINDADDRESS+x}" = x ]; then
    export SERVEROPTIONS__BINDADDRESS
fi
if [ "${SERVEROPTIONS__HOSTNAME+x}" = x ]; then
    export SERVEROPTIONS__HOSTNAME
fi
if [ "${SERVEROPTIONS__BASEPATH+x}" = x ]; then
    export SERVEROPTIONS__BASEPATH
fi
if [ "${SERVEROPTIONS__DATABASE+x}" = x ]; then
    export SERVEROPTIONS__DATABASE
fi

exec dotnet /app/Rnwood.Smtp4dev.dll "$@"
