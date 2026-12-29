# Benchmarks

Speed and memory of two builds of this app, 2026.12.29 and 2026.12.22, on an
Apple M3 Pro with 18 GB and macOS 27.3. Less is better in every row. Each figure
is a median, with the worst in brackets, and the better of the two is bold. The
difference is from 2026.12.22 to 2026.12.29, so a minus is 2026.12.29 taking
less.

One pass of `scripts/measure.sh` over the full projects took every row, on
2026-12-30, five runs of each build in front and in turn. 2026.12.29 was
51190aca7 with the changes that came with this file, and 2026.12.22 was
7dd32d148. An empty cell is a row 2026.12.22 has no way to be asked for.

[measuring.md](docs/develop/measuring.md) says what each action is, and
[measured-causes.md](docs/develop/measured-causes.md) why a figure is as it is.

## Launch

| Action                              | Unit |      2026.12.29 |    2026.12.22 | Difference |
| ----------------------------------- | ---- | --------------: | ------------: | ---------: |
| Launch to its first window          | ms   |       226 (292) | **214** (262) |        +6% |
| Memory added by coming to the front | MB   | **2.34** (2.52) |   15.5 (15.7) |       -85% |

## At rest

| Action                                            | Unit        |          2026.12.29 |      2026.12.22 | Difference |
| ------------------------------------------------- | ----------- | ------------------: | --------------: | ---------: |
| Idle CPU, no terminal                             | % of a core | **0.0518** (0.0567) |   0.179 (0.186) |       -71% |
| Memory, no terminal                               | MB          |         54.2 (54.3) |   **51.9** (52) |        +4% |
| Idle CPU, one shell in view                       | % of a core |   **0.245** (0.255) |   0.924 (0.938) |       -73% |
| Memory, one shell in view                         | MB          |     **60.4** (60.4) |       229 (229) |       -74% |
| Idle CPU, a quiet agent at work in view           | % of a core |   **0.524** (0.525) |   0.783 (0.797) |       -33% |
| Memory, a quiet agent at work in view             | MB          |     **60.5** (60.6) |       246 (246) |       -75% |
| Idle CPU, one shell out of view                   | % of a core | **0.0327** (0.0348) | 0.0379 (0.0387) |       -14% |
| Memory, one shell out of view                     | MB          |     **60.5** (60.6) |     79.7 (79.9) |       -24% |
| Idle CPU, an agent at work in view                | % of a core |     **6.45** (6.53) |     6.86 (6.88) |        -6% |
| Memory, an agent at work in view                  | MB          |       **210** (211) |       240 (241) |       -12% |
| Idle CPU, an agent printing, its state left alone | % of a core |     **4.61** (4.67) |     4.66 (4.67) |        -1% |
| Memory, an agent printing, its state left alone   | MB          |       **210** (211) |       240 (240) |       -12% |
| Idle CPU, 20 tabs of a shell                      | % of a core | **0.0481** (0.0497) |   0.778 (0.802) |       -94% |
| Memory, 20 tabs of a shell                        | MB          |     **76.9** (77.1) |       342 (344) |       -78% |

## A large repository, its Files panel and search

| Action                                                        | Unit  |      2026.12.29 |    2026.12.22 | Difference |
| ------------------------------------------------------------- | ----- | --------------: | ------------: | ---------: |
| Add a repository of 60,000 files and read its git status      | ms    |       393 (414) | **315** (641) |       +25% |
| Add a repository of 60,000 files and read its git status, CPU | ms    | **41.3** (46.6) |    86.2 (117) |       -52% |
| Files panel's first list of it                                | ms    |   **132** (137) |     509 (512) |       -74% |
| Files panel's first list of it, CPU                           | ms    | **61.5** (64.8) |     595 (603) |       -90% |
| Scroll the Files panel, worst frame                           | ms    |     8.39 (9.07) |               |            |
| Scroll the Files panel, refreshes missed                      | count |           0 (0) |               |            |
| A new file there listed on the Changes page                   | ms    |   **519** (521) |     535 (599) |        -3% |
| Search it for a word                                          | ms    |       494 (499) |     494 (501) |         0% |
| Search it for a word, CPU                                     | ms    | **69.7** (71.6) |   77.4 (78.6) |       -10% |
| Quick switcher over its files, opened and typed in            | ms    | **36.7** (37.6) |   80.1 (81.6) |       -54% |
| Quick switcher over its files, a letter more                  | ms    |   **24.2** (25) |     34.2 (37) |       -29% |
| Search files for a rare text                                  | ms    |       494 (497) | **493** (497) |         0% |
| Search files for a rare text, CPU                             | ms    | **6.96** (10.7) |   9.84 (10.5) |       -29% |
| Search files for a pattern                                    | ms    |       506 (510) | **505** (509) |         0% |
| Search files for a pattern, CPU                               | ms    |   **5.5** (6.3) |    9.2 (10.3) |       -40% |

## Files and diffs

| Action                                        | Unit  |      2026.12.29 |    2026.12.22 | Difference |
| --------------------------------------------- | ----- | --------------: | ------------: | ---------: |
| Open a file of 12 lines                       | ms    | **30.2** (42.4) | 1,457 (1,473) |       -98% |
| Open a file of 12 lines, CPU                  | ms    |   **64.5** (89) |     217 (221) |       -70% |
| Open a source file of 800 lines               | ms    | **45.3** (48.4) |     75 (88.8) |       -40% |
| Open a source file of 800 lines, CPU          | ms    | **49.4** (52.8) |     155 (170) |       -68% |
| Open a file of 16,000 lines                   | ms    | **60.2** (64.9) |     169 (176) |       -64% |
| Open a file of 16,000 lines, CPU              | ms    |   **194** (197) | 3,090 (3,160) |       -94% |
| Scroll a file, worst frame                    | ms    |     16.6 (16.7) |               |            |
| Scroll a file, refreshes missed               | count |           1 (1) |               |            |
| Turn to a file's tab already open             | ms    |   **40** (41.2) | 1,458 (1,498) |       -97% |
| Turn to a file's tab already open, CPU        | ms    | **27.6** (31.5) |     221 (232) |       -88% |
| Find another text in a long file              | ms    | **9.52** (10.5) |   10.3 (13.2) |        -7% |
| Close a file's tab                            | ms    | **1.45** (1.78) |   5.12 (5.84) |       -72% |
| Open a changed file of 180 lines              | ms    |   **39** (43.4) |     122 (145) |       -68% |
| Open a changed file of 180 lines, CPU         | ms    | **44.8** (49.8) |     184 (187) |       -76% |
| Open a diff of a third of a file's lines      | ms    |   **68.7** (71) |     380 (381) |       -82% |
| Open a diff of a third of a file's lines, CPU | ms    |   **107** (107) | 1,420 (1,420) |       -92% |
| Open All changes over 400 files               | ms    |   **110** (111) |     136 (137) |       -19% |
| Open All changes over 400 files, CPU          | ms    | **83.9** (90.5) |     385 (389) |       -78% |
| Memory, All changes open                      | MB    |   **143** (143) |     200 (200) |       -29% |
| Scroll All changes, worst frame               | ms    |     9.21 (9.92) |               |            |
| Scroll All changes, refreshes missed          | count |           0 (0) |               |            |

## Terminals

| Action                                  | Unit  |        2026.12.29 |      2026.12.22 | Difference |
| --------------------------------------- | ----- | ----------------: | --------------: | ---------: |
| Open a tab, to its shell's prompt       | ms    |    **70.4** (103) |      97.7 (144) |       -28% |
| Open a tab, to its shell's prompt, CPU  | ms    |     **55.2** (65) |      99.4 (109) |       -44% |
| Run a command in it, to its output      | ms    |        3.85 (8.4) | **2.51** (5.07) |       +54% |
| Split it, to the new pane's prompt      | ms    |   **34.9** (43.4) |     67.8 (70.3) |       -49% |
| Split it, to the new pane's prompt, CPU | ms    |   **42.9** (49.7) |     81.1 (85.5) |       -47% |
| Close a tab of two panes                | ms    |  **0.898** (1.03) |     5.86 (6.29) |       -85% |
| Print 200 MB of coloured lines          | ms    |     **869** (876) |       873 (893) |         0% |
| Print 200 MB of coloured lines, CPU     | ms    | **2,280** (2,300) |   2,320 (2,360) |        -2% |
| Print 10,000 held frames                | ms    |         121 (122) |       121 (123) |         0% |
| Print 10,000 held frames, CPU           | ms    |         247 (249) |   **179** (185) |       +38% |
| Scroll a terminal, worst frame          | ms    |       8.37 (8.37) |                 |            |
| Scroll a terminal, refreshes missed     | count |             0 (0) |                 |            |

## Worktrees and the sidebar

| Action                                                 | Unit  |      2026.12.29 |  2026.12.22 | Difference |
| ------------------------------------------------------ | ----- | --------------: | ----------: | ---------: |
| Add a project of 150 worktrees                         | ms    |   **100** (106) |   490 (497) |       -80% |
| Add a project of 150 worktrees, CPU                    | ms    |   **295** (350) |   698 (751) |       -58% |
| Quick switcher over its worktrees, opened and typed in | ms    | **37.5** (43.7) |   88 (90.6) |       -57% |
| Quick switcher over its worktrees, a letter more       | ms    |   **16** (18.2) | 34.2 (38.1) |       -53% |
| Turn to another worktree                               | ms    |  **1.5** (2.13) | 4.01 (5.42) |       -63% |
| Turn to another worktree, CPU                          | ms    | **41.6** (59.9) |  95.9 (159) |       -57% |
| Make a worktree                                        | ms    |   **90** (91.1) | 647 (1,091) |       -86% |
| Make a worktree, CPU                                   | ms    | **54.8** (62.6) |   123 (168) |       -55% |
| Remove a worktree and its branch                       | ms    | **74.6** (77.5) |   112 (117) |       -34% |
| Scroll the sidebar, worst frame                        | ms    |     19.2 (21.4) |             |            |
| Scroll the sidebar, refreshes missed                   | count |           2 (2) |             |            |

## Agents Dashboard and Settings

| Action                         | Unit |      2026.12.29 |      2026.12.22 | Difference |
| ------------------------------ | ---- | --------------: | --------------: | ---------: |
| Show the Agents Dashboard      | ms   | **1.32** (1.45) |     2.66 (3.02) |       -50% |
| Show the Agents Dashboard, CPU | ms   | **39.5** (48.4) |     40.9 (47.6) |        -3% |
| Show Settings                  | ms   | **1.27** (1.35) |       26 (29.9) |       -95% |
| Show Settings, CPU             | ms   |     73.2 (75.8) | **63.2** (66.8) |       +16% |

## Saves to disk

| Action                                  | Unit  |  2026.12.29 |  2026.12.22 | Difference |
| --------------------------------------- | ----- | ----------: | ----------: | ---------: |
| Resize a split in 60 steps, saves       | count |       1 (1) |       1 (1) |         0% |
| Resize a split in 60 steps, written     | KB    | 16.4 (16.4) | 16.4 (16.4) |         0% |
| Resize the sidebar in 60 steps, saves   | count |       1 (1) |   **0** (0) |            |
| Resize the sidebar in 60 steps, written | KB    |   4.1 (4.1) |   **0** (0) |            |
| Open 5 tabs and select 55, saves        | count |       1 (1) |       1 (1) |         0% |
| Open 5 tabs and select 55, written      | KB    | 20.5 (20.5) | 20.5 (20.5) |         0% |
