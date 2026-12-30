_pod_manual_70_6f_64_6c_61_62() {
    local node=0 i word pending='' cur="${COMP_WORDS[COMP_CWORD]}"
    local -a choices=()
    COMPREPLY=()
    for ((i=1; i<COMP_CWORD; i++)); do
        word=${COMP_WORDS[i]}
        if [[ -n $pending ]]; then pending=''; continue; fi
        [[ $word == -- ]] && return 0
        case "$node:$word" in
            '0:list') node=1 ;;
            '0:check') node=2 ;;
            '0:run') node=3 ;;
            '0:man') node=4 ;;
            '0:--podlab-probe-child'|'0:--podlab-lab') pending=$word ;;
            '2:--report'|'2:--network'|'2:--network-other'|'2:--network-literal'|'2:--network-closed') pending=$word ;;
            '3:--allow-connect'|'3:--serve'|'3:--serve-ca'|'3:--expect-exit'|'3:--expect-stderr') pending=$word ;;
        esac
    done
    if [[ -n $pending ]]; then
        case "$node:$pending" in
        esac
    else
        case $node in
            0) choices=('list' 'check' 'run' 'man' '-V' '--version' '-h' '--help' '--podlab-probe-child' '--podlab-lab') ;;
            1) choices=('-h' '--help') ;;
            2) choices=('--report' '--network' '--network-other' '--network-literal' '--network-closed' '-h' '--help') ;;
            3) choices=('--partial' '--allow-connect' '--way-out' '--serve' '--serve-ca' '--expect-exit' '--expect-stderr' '-h' '--help') ;;
            4) choices=('--no-pager' '--roff' '--json' '-h' '--help') ;;
        esac
    fi
    for word in "${choices[@]}"; do
        [[ $word == "$cur"* ]] && COMPREPLY+=("$word")
    done
    return 0
}
complete -o default -F _pod_manual_70_6f_64_6c_61_62 -- 'podlab'
