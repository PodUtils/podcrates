_pod_manual_70_6f_64_2d_74_72_69_61_6c() {
    local node=0 i word pending='' cur="${COMP_WORDS[COMP_CWORD]}"
    local -a choices=()
    COMPREPLY=()
    for ((i=1; i<COMP_CWORD; i++)); do
        word=${COMP_WORDS[i]}
        if [[ -n $pending ]]; then pending=''; continue; fi
        [[ $word == -- ]] && return 0
        case "$node:$word" in
            '0:run') node=1 ;;
            '0:check') node=2 ;;
            '0:man') node=3 ;;
        esac
    done
    if [[ -n $pending ]]; then
        case "$node:$pending" in
        esac
    else
        case $node in
            0) choices=('run' 'check' 'man' '-V' '--version' '-h' '--help') ;;
            1) choices=('-h' '--help') ;;
            2) choices=('-h' '--help') ;;
            3) choices=('--no-pager' '--roff' '--json' '-h' '--help') ;;
        esac
    fi
    for word in "${choices[@]}"; do
        [[ $word == "$cur"* ]] && COMPREPLY+=("$word")
    done
    return 0
}
complete -o default -F _pod_manual_70_6f_64_2d_74_72_69_61_6c -- 'pod-trial'
