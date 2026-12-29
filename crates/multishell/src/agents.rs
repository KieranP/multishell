//! What the app shows of the agents in its panes: the Agents Dashboard, each
//! pane's mark, state and workers. See docs/design/agents/board-and-pane-rows.md.

mod activity;
mod board;
mod board_cover;
mod board_layout;
mod board_view;
mod card_location;
mod cards;
mod elapsed;
mod mark;
mod pane_position;
mod running_agent;
mod worker_chip;
mod workers;

pub(crate) use activity::{
    began_for, forget_panes_but, forget_worktrees_but, hear_news, hear_summary,
    hear_worktree_states, since_summary, worktree_state,
};
pub(crate) use board::{AgentBoard, BoardLane};
pub(crate) use board_cover::{is_board_shown, set_board_shown, toggle_board};
pub(crate) use board_view::{AgentBoardEvent, AgentBoardView};
pub(crate) use cards::board_cards;
pub(crate) use elapsed::{ELAPSED_TICK, short_elapsed_since};
pub(crate) use mark::{MarkLight, PaneMark, lit_pane_mark, pane_mark};
pub(crate) use pane_position::{position_badge, position_badge_width};
pub(crate) use running_agent::{agent_at_prompt, is_agent_working_in, working_agent_in};
pub(crate) use worker_chip::{chip_width, worker_chip};
#[cfg(test)]
pub(crate) use workers::sample_worker;
pub(crate) use workers::{
    nested as nested_workers, occurrence_text, out_count, worker_count_text, worker_name,
};

#[cfg(test)]
pub(crate) use activity::take_worktree_event_for_test;
