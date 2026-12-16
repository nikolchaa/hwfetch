# bash completion for hwfetch

_hwfetch() {
    local cur prev
    cur="${COMP_WORDS[COMP_CWORD]}"
    prev="${COMP_WORDS[COMP_CWORD-1]}"

    case "$prev" in
        -c|--config)
            COMPREPLY=($(compgen -f -- "$cur"))
            return ;;
        -l|--logo)
            COMPREPLY=($(compgen -W "auto none $(hwfetch --list-logos 2>/dev/null)" -- "$cur"))
            return ;;
        -s|--modules)
            local done="${cur%,*}" last="${cur##*,}"
            [[ "$cur" == *,* ]] && done="$done," || done=""
            COMPREPLY=($(compgen -P "$done" -W "$(hwfetch --list-modules 2>/dev/null)" -- "$last"))
            compopt -o nospace 2>/dev/null
            return ;;
        --color)
            COMPREPLY=($(compgen -W "auto always never" -- "$cur"))
            return ;;
        --watch)
            return ;;
    esac

    COMPREPLY=($(compgen -W "-c --config -l --logo --logos --list-logos --list-modules
        -s --modules --json --doctor --color --stat --watch --print-config --gen-config
        -h --help -V --version" -- "$cur"))
}

complete -F _hwfetch hwfetch
