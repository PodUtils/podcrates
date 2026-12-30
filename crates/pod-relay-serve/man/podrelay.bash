_pod_manual_70_6f_64_72_65_6c_61_79() {
    local node=0 i word pending='' cur="${COMP_WORDS[COMP_CWORD]}"
    local -a choices=()
    COMPREPLY=()
    for ((i=1; i<COMP_CWORD; i++)); do
        word=${COMP_WORDS[i]}
        if [[ -n $pending ]]; then pending=''; continue; fi
        [[ $word == -- ]] && return 0
        case "$node:$word" in
            '0:serve') node=1 ;;
            '0:print-unit') node=2 ;;
            '0:mint') node=3 ;;
            '0:docs') node=4 ;;
            '0:conform') node=5 ;;
            '0:man') node=6 ;;
            '1:--name'|'1:--cert'|'1:--key'|'1:--acme-dir'|'1:--acme-ca'|'1:--ca-file'|'1:--https'|'1:--http'|'1:--stun'|'1:--qad'|'1:--iroh-secret'|'1:--forward-secret'|'1:--mint'|'1:--net'|'1:--list-ttl'|'1:--list-stale'|'1:--state'|'1:--nets'|'1:--nets-lists'|'1:--deployment'|'1:--list-key'|'1:--sshd'|'1:--proxy-protocol'|'1:--cover'|'1:--cover-server'|'1:--cover-script'|'1:--cover-issuer-key'|'1:--cover-issuer-public'|'1:--control-socket'|'1:--route'|'1:--max-session-mib'|'1:--reverse-queue-mib'|'1:--session-hours'|'1:--idle'|'1:--keepalive'|'1:--connect'|'1:--resume-deadline'|'1:--resume-budget'|'1:--resume-host'|'1:--derp-keys'|'1:--derp-keys-url'|'1:--derp-keys-token'|'1:--derp-keys-copy'|'1:--max-connections'|'1:--max-connections-per-address'|'1:--memory-ceiling') pending=$word ;;
            '2:--program'|'2:--name'|'2:--cert'|'2:--key'|'2:--acme-dir'|'2:--acme-ca'|'2:--ca-file'|'2:--https'|'2:--http'|'2:--stun'|'2:--qad'|'2:--iroh-secret'|'2:--forward-secret'|'2:--mint'|'2:--net'|'2:--list-ttl'|'2:--list-stale'|'2:--state'|'2:--nets'|'2:--nets-lists'|'2:--deployment'|'2:--list-key'|'2:--sshd'|'2:--proxy-protocol'|'2:--cover'|'2:--cover-server'|'2:--cover-script'|'2:--cover-issuer-key'|'2:--cover-issuer-public'|'2:--control-socket'|'2:--route'|'2:--max-session-mib'|'2:--reverse-queue-mib'|'2:--session-hours'|'2:--idle'|'2:--keepalive'|'2:--connect'|'2:--resume-deadline'|'2:--resume-budget'|'2:--resume-host'|'2:--derp-keys'|'2:--derp-keys-url'|'2:--derp-keys-token'|'2:--derp-keys-copy'|'2:--max-connections'|'2:--max-connections-per-address'|'2:--memory-ceiling') pending=$word ;;
            '3:--scope'|'3:--secret'|'3:--life') pending=$word ;;
            '5:--target'|'5:--addr'|'5:--ca-file'|'5:--stun-port'|'5:--qad-port'|'5:--timeout') pending=$word ;;
        esac
    done
    if [[ -n $pending ]]; then
        case "$node:$pending" in
        esac
    else
        case $node in
            0) choices=('serve' 'print-unit' 'mint' 'docs' 'conform' 'man' '-V' '--version' '-h' '--help') ;;
            1) choices=('--name' '--cert' '--key' '--acme' '--acme-dir' '--acme-ca' '--ca-file' '--https' '--http' '--stun' '--qad' '--iroh-secret' '--iroh-open' '--forward-secret' '--mint' '--net' '--list-ttl' '--list-stale' '--state' '--nets' '--nets-lists' '--deployment' '--list-key' '--no-cleartext' '--no-http2' '--sshd' '--proxy-protocol' '--cover' '--no-cover' '--cover-server' '--cover-script' '--cover-issuer-key' '--cover-issuer-public' '--control-socket' '--allow-private' '--route' '--max-session-mib' '--reverse-queue-mib' '--session-hours' '--idle' '--keepalive' '--connect' '--resume-deadline' '--resume-budget' '--resume-host' '--derp-keys' '--derp-keys-url' '--derp-keys-token' '--derp-keys-copy' '--derp-open' '--max-connections' '--max-connections-per-address' '--memory-ceiling' '-h' '--help') ;;
            2) choices=('--program' '--name' '--cert' '--key' '--acme' '--acme-dir' '--acme-ca' '--ca-file' '--https' '--http' '--stun' '--qad' '--iroh-secret' '--iroh-open' '--forward-secret' '--mint' '--net' '--list-ttl' '--list-stale' '--state' '--nets' '--nets-lists' '--deployment' '--list-key' '--no-cleartext' '--no-http2' '--sshd' '--proxy-protocol' '--cover' '--no-cover' '--cover-server' '--cover-script' '--cover-issuer-key' '--cover-issuer-public' '--control-socket' '--allow-private' '--route' '--max-session-mib' '--reverse-queue-mib' '--session-hours' '--idle' '--keepalive' '--connect' '--resume-deadline' '--resume-budget' '--resume-host' '--derp-keys' '--derp-keys-url' '--derp-keys-token' '--derp-keys-copy' '--derp-open' '--max-connections' '--max-connections-per-address' '--memory-ceiling' '-h' '--help') ;;
            3) choices=('--scope' '--secret' '--life' '-h' '--help') ;;
            4) choices=('--full' '-h' '--help') ;;
            5) choices=('--target' '--addr' '--ca-file' '--stun-port' '--qad-port' '--timeout' '--json' '-h' '--help') ;;
            6) choices=('--no-pager' '--roff' '--json' '-h' '--help') ;;
        esac
    fi
    for word in "${choices[@]}"; do
        [[ $word == "$cur"* ]] && COMPREPLY+=("$word")
    done
    return 0
}
complete -o default -F _pod_manual_70_6f_64_72_65_6c_61_79 -- 'podrelay'
