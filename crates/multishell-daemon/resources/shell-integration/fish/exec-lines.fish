# What an `exec` line leaves in the pane, which both of init.fish's halves ask.
# docs/design/terminals/shell-integration.md.

# A shell exec'd to sit at its prompt keeps the pid and reports nothing, so a
# start sent for it held the pane Running until it closed. One given a command runs it.
function _multishell_execs_a_shell_at_its_prompt
    test "$argv[1]" = exec; or return 1
    set -l program $argv[2]
    contains -- "$program" '$SHELL' '${SHELL}'; and set program $SHELL
    string match -q --regex '(^|/)(zsh|bash|sh|dash|ksh|fish|tcsh|csh|nu)$' -- "$program"; or return 1
    set -l takes_value 0
    for word in $argv[3..]
        if test $takes_value = 1
            set takes_value 0
            continue
        end
        # fish's -C is a line run before its prompt, not a command in place of one.
        if string match -q --regex '^(-[^-]*c.*|--command(=.*)?|--commands)$' -- $word
            return 1
        else if contains -- $word -o +o -O +O -C --rcfile --init-file --init-command --emulate
            set takes_value 1
        else if not string match -q --regex '^[-+]' -- $word
            return 1
        end
    end
    return 0
end
