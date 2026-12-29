# What init.fish adds in a Ghostty pane to the marks fish writes itself: an
# exec'd shell's and the cursor's shape. docs/design/terminals/shell-integration.md.

# fish marks a command's start before this runs, which a prompt's start takes back.
function _multishell_exec_marks --on-event fish_preexec
    set -l words
    printf '%s' $argv[1] | read --null --tokenize --list --local words
    _multishell_execs_a_shell_at_its_prompt $words; and printf '\e]133;A\a\e]133;I\a'
end

# A bar to type in, the configured shape back for a program. fish's own vi-mode
# handler draws every shape itself, so ours stands back.
if _multishell_has_feature cursor
    function _multishell_prompt_cursor --on-event fish_prompt
        functions -q fish_vi_cursor_handle; and return
        set -l shape 5
        _multishell_has_feature cursor:steady; and set shape 6
        printf '\e[%s q' $shape
    end

    function _multishell_program_cursor --on-event fish_preexec
        functions -q fish_vi_cursor_handle; or printf '\e[0 q'
    end
end
