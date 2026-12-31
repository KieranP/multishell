# The merge path

The pull request page under its card: the steps a merge goes through, on a rail
ending at the merge. Steps rather than a banner of reasons above a flat list,
which would say each reason twice and, with eight or more checks, leave the
failing one among the passing ones.

- **The step order is the page's**, as GitHub imposes none.
- **"A rule on" the base shows only where nothing else accounts for the host's
  blocked**, such as a rule for signed commits, which no read here can see.
- **A merged or closed pull request lists no conflicts, base or rule step**, as
  GitHub has stopped working conflicts out, though it still answers BEHIND or
  BLOCKED. It lists a review step only where it was approved, as nothing waits
  on a review now.
- **Every check is under Checks, in the host's order**, each required one
  tagged. The step's glyph is the worst required check's, as only those hold a
  merge back.
- **A required check that did not run lets a merge pass**, and so does one on
  hold or of unknown status, which count as not run. One cancelled once started
  counts as failing, as GitHub lets a required check through only on a pass or a
  skip.
- **A disabled Merge says how many steps are left**, rather than no button until
  it can act. What makes it offer a merge is in
  [create-and-merge.md](create-and-merge.md).
- **A merge the host took shows no button until the list shows it**, or Merge
  When Ready's pending checks would call for a click already made.
- **The words are the theme's text colour, not its secondary grey**: at 11 pt
  the grey measures 4.0:1 on the panel in Multishell Light.
- **Unresolved review threads are not counted among the steps left**, as a
  thread holds no merge back. See [send-feedback.md](send-feedback.md).

## Reviewed and left as is

- **A merged pull request says "Merged into main" on the card and at the path's
  end.** The card's state line is shared with the row's tooltip; the end is the
  rail's last stop.
- **"2 of 3 required passed" takes its plural from the total.** English reads
  the same either way, and a translation may choose its form by either number.
- **A merged pull request does not say what is left in the worktree.** The
  sidebar does not grey Remove over uncommitted or unpushed work; its removal
  dialog warns of the changed files instead.
