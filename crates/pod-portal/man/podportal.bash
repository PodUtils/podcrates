_pod_manual_70_6f_64_70_6f_72_74_61_6c() {
    local node=0 i word pending='' cur="${COMP_WORDS[COMP_CWORD]}"
    local -a choices=()
    COMPREPLY=()
    for ((i=1; i<COMP_CWORD; i++)); do
        word=${COMP_WORDS[i]}
        if [[ -n $pending ]]; then pending=''; continue; fi
        [[ $word == -- ]] && return 0
        case "$node:$word" in
            '0:serve') node=1 ;;
            '0:status') node=2 ;;
            '0:node') node=3 ;;
            '0:connect') node=4 ;;
            '0:check-owner') node=5 ;;
            '0:man') node=6 ;;
            '1:--listen'|'1:--wait-port'|'1:--kill-hung'|'1:--path'|'1:--target'|'1:--target-header'|'1:--token-header'|'1:--token-file'|'1:--token-sha256-file'|'1:--token-form'|'1:--origin'|'1:--max-connections'|'1:--queue'|'1:--max-ahead'|'1:--ahead-life'|'1:--resume'|'1:--ping'|'1:--dead-after'|'1:--stall-after'|'1:--max-message'|'1:--status-socket'|'1:--log'|'1:--log-file'|'1:--drain') pending=$word ;;
            '2:--socket') pending=$word ;;
            '3:--pair-file'|'3:--to'|'3:--to-owner'|'3:--sessions'|'3:--keep'|'3:--status-file'|'3:--ca-file') pending=$word ;;
            '4:--pair-file'|'4:--ca-file') pending=$word ;;
        esac
    done
    if [[ -n $pending ]]; then
        case "$node:$pending" in
        esac
    else
        case $node in
            0) choices=('serve' 'status' 'node' 'connect' 'check-owner' 'man' '-V' '--version' '-h' '--help') ;;
            1) choices=('--listen' '--wait-port' '--replace' '--kill-hung' '--supervise' '--supervised' '--path' '--target' '--allow-remote-target' '--target-header' '--token-header' '--token-file' '--token-sha256-file' '--token-form' '--origin' '--max-connections' '--queue' '--max-ahead' '--ahead-life' '--resume' '--ping' '--dead-after' '--stall-after' '--max-message' '--status-socket' '--log' '--log-file' '--drain' '-h' '--help') ;;
            2) choices=('--socket' '--json' '-h' '--help') ;;
            3) choices=('--pair-file' '--to' '--to-owner' '--allow-remote-target' '--sessions' '--keep' '--json' '--status-file' '--ca-file' '--allow-cleartext-proxy-password' '-h' '--help') ;;
            4) choices=('--pair-file' '--hold-stdin' '--ca-file' '--allow-cleartext-proxy-password' '-h' '--help') ;;
            5) choices=('-h' '--help') ;;
            6) choices=('--no-pager' '--roff' '--json' '-h' '--help') ;;
        esac
    fi
    for word in "${choices[@]}"; do
        [[ $word == "$cur"* ]] && COMPREPLY+=("$word")
    done
    return 0
}
complete -o default -F _pod_manual_70_6f_64_70_6f_72_74_61_6c -- 'podportal'
