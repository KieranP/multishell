extension Helper {
  static let filesUsage = """
    usage: multishell files list
        Print the Files panel's list as JSON, as it draws it now: the
        worktree, files or git, the filter, whether git's list is still
        being read, and each row with its depth, change and line counts.
        Refused while the panel is shut or shows Search, Review, a pull request
        or a CI page (`ui menu "View > Files Pane"` opens it), and while the main
        window is closed, covered or minimized, as the panel reads nothing
        then.
    usage: multishell files filter [TEXT]
        Filter the list as typing in its field does; no TEXT clears it.
        Prints the list.
    usage: multishell files expand|collapse PATH
        Open or close the folder at PATH in the list, as its chevron does,
        and print the list. PATH is the row's, as `files list` prints it.
    usage: multishell files search TEXT [--case] [--word] [--regex] [--paths SPECS]
        Search the files git tracks or would add in the worktree in view, as
        the panel's Search page does, and print what it found as JSON once git
        has answered: each file and its matching lines. It stops past 5,000
        matches, though a first line holding more is kept whole. --case matches
        case, --word whole words, --regex reads TEXT as a POSIX extended
        expression. --paths takes git pathspecs split at spaces; one starting !
        leaves its paths out. A TEXT starting with - goes last, after --:
        `files search --case -- -x`.

    """
}
