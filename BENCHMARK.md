# Benchmarks

Speed and memory of this app beside an earlier build, on an Apple M3 Pro with 18
GB and macOS 27.3. Less is better in every row. Each figure is a median, with
the worst in brackets where it was kept, and the better of the two is bold. The
difference is from the earlier build to this app, so a minus is this app taking
less.

- **Taken `whole`** is a pass of `scripts/measure.sh` over the full projects,
  five launches of each app, in front, on 2026-12-24. This app was the build of
  that morning, the earlier build 2026.12.6 (16c77c5a).
- **`trial`** is one launch of each app over the small projects, in front, with
  two of each action. This app was that evening's build, the earlier one
  2026.12.22 (7dd32d148).
- **`alone`** is one figure measured by itself, the two apps in turn, after the
  whole pass.

Compare a row across, and `whole` only with `whole`.
[measuring.md](docs/develop/measuring.md) says what each action is, and
[measured-causes.md](docs/develop/measured-causes.md) why a figure is as it is.

| Action                                                             | Unit        | Taken |           This app |   Earlier build | Difference |
| ------------------------------------------------------------------ | ----------- | ----- | -----------------: | --------------: | ---------: |
| Launch to its first window                                         | s           | whole |          **0.224** |           0.228 |        -2% |
| Memory added by coming to the front                                | MB          | whole |           **2.38** |            15.1 |       -84% |
| Idle CPU, no terminal                                              | % of a core | whole |          **0.151** |           0.162 |        -7% |
| Memory, no terminal                                                | MB          | whole |               70.5 |        **50.9** |       +39% |
| Idle CPU, one shell in view                                        | % of a core | whole |          **0.268** |           0.903 |       -70% |
| Memory, one shell in view                                          | MB          | whole |           **73.7** |             245 |       -70% |
| Idle CPU, a quiet agent at work in view                            | % of a core | whole |          **0.601** |           0.735 |       -18% |
| Memory, a quiet agent at work in view                              | MB          | whole |           **76.4** |             245 |       -69% |
| Idle CPU, one shell out of view                                    | % of a core | whole |              0.138 |      **0.0331** |      +317% |
| Memory, one shell out of view                                      | MB          | whole |           **74.1** |            79.2 |        -6% |
| Idle CPU, an agent at work in view                                 | % of a core | whole |               7.09 |        **6.35** |       +12% |
| Memory, an agent at work in view                                   | MB          | whole |            **191** |             242 |       -21% |
| Idle CPU, 20 tabs of a shell                                       | % of a core | whole |          **0.167** |           0.753 |       -78% |
| Memory, 20 tabs of a shell                                         | MB          | whole |           **85.8** |             338 |       -75% |
| Resize a split in 60 steps, saves                                  | count       | whole |                  1 |               1 |         0% |
| Resize a split in 60 steps, written                                | KB          | whole |               16.4 |            16.4 |         0% |
| Resize the sidebar in 60 steps, saves                              | count       | whole |                  1 |           **0** |            |
| Resize the sidebar in 60 steps, written                            | KB          | whole |                4.1 |           **0** |            |
| Open 5 tabs and select 55, saves                                   | count       | whole |                  1 |               1 |         0% |
| Open 5 tabs and select 55, written                                 | KB          | whole |               20.5 |            20.5 |         0% |
| Add a repository of 60,000 files and read its git status           | s           | whole |          **0.334** |           0.629 |       -47% |
| Add a repository of 60,000 files and read its git status, CPU      | s           | whole |         **0.0447** |           0.104 |       -57% |
| Files panel's first list of it                                     | s           | whole |          **0.122** |           0.501 |       -76% |
| Files panel's first list of it, CPU                                | s           | whole |         **0.0623** |           0.577 |       -89% |
| A new file there listed on the Changes page                        | s           | whole |            **0.5** |           0.593 |       -16% |
| Search it for a word                                               | s           | whole |              0.503 |       **0.496** |        +1% |
| Search it for a word, CPU                                          | s           | whole |         **0.0734** |          0.0775 |        -5% |
| Quick switcher over its files, opened and typed in                 | s           | whole |         **0.0457** |          0.0778 |       -41% |
| Quick switcher over its files, a letter more                       | s           | whole |          **0.024** |          0.0374 |       -36% |
| Open a file of 16,000 lines                                        | s           | whole |          **0.057** |           0.171 |       -67% |
| Open a file of 16,000 lines, CPU                                   | s           | whole |          **0.181** |            3.02 |       -94% |
| Open a diff of a third of a file's lines                           | s           | whole |         **0.0725** |           0.375 |       -81% |
| Open a diff of a third of a file's lines, CPU                      | s           | whole |         **0.0997** |            1.34 |       -93% |
| Open All changes over 400 files                                    | s           | whole |          **0.113** |           0.137 |       -18% |
| Open All changes over 400 files, CPU                               | s           | whole |         **0.0894** |           0.387 |       -77% |
| Memory, All changes open                                           | MB          | whole |            **108** |             201 |       -46% |
| Print 200 MB of coloured lines                                     | s           | whole |              0.879 |       **0.872** |        +1% |
| Print 200 MB of coloured lines, CPU                                | s           | whole |                2.3 |             2.3 |         0% |
| Print 10,000 held frames                                           | s           | whole |              0.123 |       **0.121** |        +2% |
| Print 10,000 held frames, CPU                                      | s           | whole |              0.245 |       **0.183** |       +34% |
| Add a project of 150 worktrees                                     | s           | whole |          **0.101** |           0.496 |       -80% |
| Add a project of 150 worktrees, CPU                                | s           | whole |          **0.374** |           0.704 |       -47% |
| Quick switcher over its worktrees, opened and typed in             | s           | whole |         **0.0356** |          0.0863 |       -59% |
| Quick switcher over its worktrees, a letter more                   | s           | whole |        **0.00752** |          0.0367 |       -80% |
| Scroll the Files panel, worst frame                                | ms          | whole |        8.39 (9.51) |                 |            |
| Scroll the Files panel, refreshes missed                           | count       | whole |              0 (0) |                 |            |
| Scroll a file, worst frame                                         | ms          | whole |          15 (16.6) |                 |            |
| Scroll a file, refreshes missed                                    | count       | whole |              1 (1) |                 |            |
| Scroll All changes, worst frame                                    | ms          | whole |        16.1 (16.6) |                 |            |
| Scroll All changes, refreshes missed                               | count       | whole |              2 (2) |                 |            |
| Scroll a terminal, worst frame                                     | ms          | whole |        16.6 (16.7) |                 |            |
| Scroll a terminal, refreshes missed                                | count       | whole |              1 (1) |                 |            |
| Scroll the sidebar, worst frame                                    | ms          | whole |          21 (21.6) |                 |            |
| Scroll the sidebar, refreshes missed                               | count       | whole |              2 (2) |                 |            |
| Open a file of 12 lines                                            | ms          | trial |    **30.3** (33.7) |     80.5 (82.3) |       -62% |
| Open a file of 12 lines, CPU                                       | ms          | trial |      **62.9** (83) |       125 (137) |       -50% |
| Open a source file of 800 lines                                    | ms          | trial |    **38.7** (42.1) |       77.2 (86) |       -50% |
| Open a source file of 800 lines, CPU                               | ms          | trial |    **47.9** (50.1) |       157 (158) |       -70% |
| Turn to a file's tab already open                                  | ms          | trial |    **31.4** (36.9) |     75.7 (77.5) |       -58% |
| Turn to a file's tab already open, CPU                             | ms          | trial |    **24.3** (30.5) |     94.8 (96.9) |       -74% |
| Find another text in a file of 2,000 lines                         | ms          | trial |    **3.36** (3.38) |     3.79 (3.89) |       -11% |
| Open a changed file of 180 lines                                   | ms          | trial |    **40.8** (44.1) |       125 (125) |       -67% |
| Open a changed file of 180 lines, CPU                              | ms          | trial |    **44.9** (45.9) |       158 (166) |       -72% |
| Close a file's tab                                                 | ms          | trial |    **1.14** (1.35) |      4.7 (5.32) |       -76% |
| Search 600 files for a rare text                                   | ms          | trial |        35.7 (36.2) | **28.2** (29.1) |       +27% |
| Search 600 files for a rare text, CPU                              | ms          | trial |    **4.25** (4.62) |     8.27 (8.39) |       -49% |
| Search 600 files for a pattern                                     | ms          | trial |        37.3 (39.8) |   **31** (31.9) |       +20% |
| Search 600 files for a pattern, CPU                                | ms          | trial |     **4.4** (5.28) |     8.11 (9.57) |       -46% |
| Open a tab, to its shell's prompt                                  | ms          | trial |    **63.7** (87.2) |      92.6 (119) |       -31% |
| Open a tab, to its shell's prompt, CPU                             | ms          | trial |      **52.6** (57) |      91.5 (104) |       -42% |
| Run a command in it, to its output                                 | ms          | trial |        3.27 (3.38) | **2.96** (3.81) |       +10% |
| Split it, to the new pane's prompt                                 | ms          | trial |    **38.2** (38.4) |         62 (64) |       -38% |
| Split it, to the new pane's prompt, CPU                            | ms          | trial |    **46.6** (48.9) |     73.7 (75.5) |       -37% |
| Close a tab of two panes                                           | ms          | trial |   **0.96** (0.977) |      5.65 (5.7) |       -83% |
| Turn to another worktree                                           | ms          | trial |     **1.34** (1.6) |     3.37 (3.78) |       -60% |
| Turn to another worktree, CPU                                      | ms          | trial |    **30.3** (44.2) |        97 (151) |       -69% |
| Make a worktree                                                    | ms          | trial |      **490** (792) |       596 (633) |       -18% |
| Make a worktree, CPU                                               | ms          | trial |    **70.8** (91.5) |       112 (118) |       -37% |
| Remove a worktree and its branch                                   | ms          | trial |    **70.2** (77.3) |       107 (108) |       -34% |
| Show the Agents Dashboard                                          | ms          | trial |     **1.19** (1.2) |       1.4 (1.5) |       -15% |
| Show the Agents Dashboard, CPU                                     | ms          | trial |    **32.7** (34.9) |     34.2 (34.3) |        -4% |
| Show Settings                                                      | ms          | trial |    **1.05** (1.11) |       27.7 (28) |       -96% |
| Show Settings, CPU                                                 | ms          | trial |        68.7 (69.9) | **55.8** (62.6) |       +23% |
| Idle CPU, one shell out of view, over 20 seconds                   | % of a core | alone | **0.013 to 0.016** |  0.021 to 0.023 |       -34% |
| Idle CPU, an agent printing, its state left alone, over 20 seconds | % of a core | alone |               4.15 |        **3.57** |       +16% |
