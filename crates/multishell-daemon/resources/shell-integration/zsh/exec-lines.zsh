# What an `exec` line leaves in the pane, which both of init.zsh's halves ask.
# docs/design/terminals/shell-integration.md.

# The program an `exec` line runs, then its words, left in `reply`: exec's
# flags and assignments dropped, and `-a`'s name, which the program is given.
_multishell_exec_words() {
  shift
  while [[ ${1-} == (-*|*=*) ]]; do
    [[ $1 == (-a|-[^-]*a) ]] && shift
    (( $# )) && shift
  done
  # The words are unexpanded; `exec "$SHELL"` is the reload pyenv and nvm document.
  local program=${(Q)1-}
  case $program in
    ('$SHELL'|'${SHELL}') program=${SHELL-} ;;
  esac
  (( $# )) && shift
  reply=("$program" "$@")
}

# A shell exec'd to sit at its prompt keeps the pid and reports nothing, so a
# start sent for it held the pane Running until it closed. One given a command runs it.
_multishell_execs_a_shell_at_its_prompt() {
  [[ $1 == exec ]] || return 1
  local -a reply
  _multishell_exec_words "$@"
  [[ ${reply[1]:t} == (zsh|bash|sh|dash|ksh|fish|tcsh|csh|nu) ]] || return 1
  set -- "${(@)reply[2,-1]}"
  # fish's -C is a line run before its prompt, not a command in place of one.
  while (( $# )); do
    case $1 in
      (-c|-[^-]*c*|--command|--command=*|--commands) return 1 ;;
      (-o|+o|-O|+O|-C|--rcfile|--init-file|--init-command|--emulate) shift ;;
      ([-+]*) ;;
      (*) return 1 ;;
    esac
    (( $# )) && shift
  done
  return 0
}
