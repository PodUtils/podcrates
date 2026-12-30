_pod_manual_70_6f_64_2d_72_65_6c_65_61_73_65() {
    local node=0 i word pending='' cur="${COMP_WORDS[COMP_CWORD]}"
    local -a choices=()
    COMPREPLY=()
    for ((i=1; i<COMP_CWORD; i++)); do
        word=${COMP_WORDS[i]}
        if [[ -n $pending ]]; then pending=''; continue; fi
        [[ $word == -- ]] && return 0
        case "$node:$word" in
            '0:verify') node=1 ;;
            '0:sums') node=2 ;;
            '0:index') node=3 ;;
            '0:man') node=4 ;;
            '1:--repo'|'1:--tag'|'1:--branch'|'1:--commit'|'1:--workflow'|'1:--identity'|'1:--issuer') pending=$word ;;
            '3:--target') pending=$word ;;
        esac
    done
    if [[ -n $pending ]]; then
        case "$node:$pending" in
        esac
    else
        case $node in
            0) choices=('verify' 'sums' 'index' 'man' '-V' '--version' '-h' '--help') ;;
            1) choices=('--repo' '--tag' '--branch' '--commit' '--workflow' '--identity' '--issuer' '--all' '-h' '--help') ;;
            2) choices=('--all' '-h' '--help') ;;
            3) choices=('--target' '-h' '--help') ;;
            4) choices=('--no-pager' '--roff' '--json' '-h' '--help') ;;
        esac
    fi
    for word in "${choices[@]}"; do
        [[ $word == "$cur"* ]] && COMPREPLY+=("$word")
    done
    return 0
}
complete -o default -F _pod_manual_70_6f_64_2d_72_65_6c_65_61_73_65 -- 'pod-release'
