//! How Ghostty fits each Nerd Font icon to its cells: the ranges of its
//! `src/font/nerd_font_tables.zig`, which its `nerd_font_codegen.py` writes.

use super::fit_rule::FitRule;

const ICON: FitRule = FitRule::ICON;
const COVER: FitRule = FitRule::COVER;
const STRETCH: FitRule = FitRule::STRETCH;

/// The icon of a set whose box it takes this share of: how wide, how tall, and
/// from how far left and up.
const fn icon_of(group_share: [f64; 4]) -> FitRule {
    ICON.within(group_share)
}

pub(super) fn nerd_font_rule(character: char) -> Option<FitRule> {
    let code_point = u32::from(character);
    let index = NERD_FONT_RULES.partition_point(|(_, last, _)| *last < code_point);
    let (first, _, rule) = NERD_FONT_RULES.get(index)?;
    (*first <= code_point).then_some(*rule)
}

/// The first and last of each range, in order.
static NERD_FONT_RULES: [(u32, u32, FitRule); 413] = [
    (0x23fb, 0x23fe, ICON),
    (
        0x2630,
        0x2630,
        COVER.as_tall_as_icons().in_one_cell().padded(0.05, 0.05),
    ),
    (0x2665, 0x2665, ICON),
    (0x26a1, 0x26a1, ICON),
    (
        0x276c,
        0x276d,
        COVER
            .in_one_cell()
            .padded(0.15, 0.0)
            .within([0.7142857, 0.8910615, 0.1428571, 0.0349162]),
    ),
    (
        0x276e,
        0x276f,
        COVER
            .in_one_cell()
            .padded(0.15, 0.0)
            .within([0.9885714, 0.8910615, 0.0057143, 0.0125698]),
    ),
    (0x2770, 0x2771, COVER.in_one_cell().padded(0.15, 0.0)),
    (0x2b58, 0x2b58, ICON),
    (0xe000, 0xe00a, ICON),
    (0xe0a0, 0xe0a3, ICON.as_tall_as_text()),
    (
        0xe0b0,
        0xe0b0,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .no_wider_than(0.7)
            .padded(-0.005, -0.03),
    ),
    (
        0xe0b1,
        0xe0b1,
        STRETCH.against_the_left().in_one_cell().no_wider_than(0.7),
    ),
    (
        0xe0b2,
        0xe0b2,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .no_wider_than(0.7)
            .padded(-0.005, -0.03),
    ),
    (
        0xe0b3,
        0xe0b3,
        STRETCH.against_the_right().in_one_cell().no_wider_than(0.7),
    ),
    (
        0xe0b4,
        0xe0b4,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .no_wider_than(0.59)
            .padded(-0.005, -0.03),
    ),
    (
        0xe0b5,
        0xe0b5,
        STRETCH.against_the_left().in_one_cell().no_wider_than(0.5),
    ),
    (
        0xe0b6,
        0xe0b6,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .no_wider_than(0.59)
            .padded(-0.005, -0.03),
    ),
    (
        0xe0b7,
        0xe0b7,
        STRETCH.against_the_right().in_one_cell().no_wider_than(0.5),
    ),
    (
        0xe0b8,
        0xe0b8,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .padded(-0.005, -0.025),
    ),
    (0xe0b9, 0xe0b9, STRETCH.against_the_left().in_one_cell()),
    (
        0xe0ba,
        0xe0ba,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .padded(-0.005, -0.025),
    ),
    (0xe0bb, 0xe0bb, STRETCH.against_the_right().in_one_cell()),
    (
        0xe0bc,
        0xe0bc,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .padded(-0.005, -0.025),
    ),
    (0xe0bd, 0xe0bd, STRETCH.against_the_left().in_one_cell()),
    (
        0xe0be,
        0xe0be,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .padded(-0.005, -0.025),
    ),
    (0xe0bf, 0xe0bf, STRETCH.against_the_right().in_one_cell()),
    (
        0xe0c0,
        0xe0c0,
        STRETCH.against_the_left().padded(-0.005, -0.025),
    ),
    (0xe0c1, 0xe0c1, STRETCH.against_the_left()),
    (
        0xe0c2,
        0xe0c2,
        STRETCH.against_the_right().padded(-0.005, -0.025),
    ),
    (0xe0c3, 0xe0c3, STRETCH.against_the_right()),
    (
        0xe0c4,
        0xe0c4,
        STRETCH
            .against_the_left()
            .no_wider_than(0.86)
            .padded(0.015, 0.015),
    ),
    (
        0xe0c5,
        0xe0c5,
        STRETCH
            .against_the_right()
            .no_wider_than(0.86)
            .padded(0.015, 0.015),
    ),
    (
        0xe0c6,
        0xe0c6,
        STRETCH
            .against_the_left()
            .no_wider_than(0.78)
            .padded(0.015, 0.015),
    ),
    (
        0xe0c7,
        0xe0c7,
        STRETCH
            .against_the_right()
            .no_wider_than(0.78)
            .padded(0.015, 0.015),
    ),
    (
        0xe0c8,
        0xe0c8,
        STRETCH.against_the_left().padded(-0.005, -0.025),
    ),
    (
        0xe0ca,
        0xe0ca,
        STRETCH.against_the_right().padded(-0.005, -0.025),
    ),
    (
        0xe0cc,
        0xe0cc,
        STRETCH
            .against_the_left()
            .no_wider_than(0.85)
            .padded(-0.005, -0.01),
    ),
    (
        0xe0cd,
        0xe0cd,
        STRETCH.against_the_left().no_wider_than(0.865),
    ),
    (0xe0ce, 0xe0ce, ICON.as_tall_as_text().against_the_left()),
    (0xe0cf, 0xe0cf, ICON.as_tall_as_text()),
    (0xe0d0, 0xe0d1, ICON.as_tall_as_text().against_the_left()),
    (
        0xe0d2,
        0xe0d2,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .no_wider_than(0.7)
            .padded(-0.005, -0.01),
    ),
    (
        0xe0d4,
        0xe0d4,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .no_wider_than(0.7)
            .padded(-0.005, -0.01),
    ),
    (
        0xe0d6,
        0xe0d6,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .no_wider_than(0.7)
            .padded(-0.005, -0.025),
    ),
    (
        0xe0d7,
        0xe0d7,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .no_wider_than(0.7)
            .padded(-0.005, -0.025),
    ),
    (0xe200, 0xe2a9, ICON),
    (0xe300, 0xe300, icon_of([1.0, 0.8984375, 0.0, 0.0986328])),
    (0xe301, 0xe301, icon_of([1.0, 0.8798828, 0.0, 0.1171875])),
    (0xe302, 0xe302, icon_of([1.0, 0.7646484, 0.0, 0.2314453])),
    (0xe303, 0xe303, icon_of([1.0, 0.8789062, 0.0, 0.1171875])),
    (0xe304, 0xe304, icon_of([1.0, 0.9755859, 0.0, 0.0244141])),
    (0xe305, 0xe305, icon_of([1.0, 0.9960938, 0.0, 0.0019531])),
    (0xe306, 0xe306, icon_of([1.0, 0.9863281, 0.0, 0.0097656])),
    (0xe307, 0xe307, icon_of([1.0, 0.9951172, 0.0, 0.0039062])),
    (0xe308, 0xe308, icon_of([1.0, 0.9785156, 0.0, 0.0195312])),
    (0xe309, 0xe309, icon_of([1.0, 0.9736328, 0.0, 0.0214844])),
    (0xe30a, 0xe30a, icon_of([1.0, 0.9648438, 0.0, 0.0302734])),
    (0xe30b, 0xe30b, icon_of([1.0, 0.84375, 0.0, 0.1513672])),
    (0xe30c, 0xe30c, icon_of([1.0, 0.8027344, 0.0, 0.1835938])),
    (0xe30d, 0xe30d, icon_of([1.0, 0.7753906, 0.0, 0.1083984])),
    (0xe30e, 0xe30e, icon_of([1.0, 0.9833984, 0.0, 0.0166016])),
    (0xe30f, 0xe30f, icon_of([1.0, 0.9716797, 0.0, 0.0263672])),
    (0xe310, 0xe310, icon_of([1.0, 0.6621094, 0.0, 0.0986328])),
    (0xe311, 0xe311, icon_of([1.0, 0.6425781, 0.0, 0.1171875])),
    (0xe312, 0xe312, icon_of([1.0, 0.5322266, 0.0, 0.2314453])),
    (0xe313, 0xe313, icon_of([1.0, 0.6416016, 0.0, 0.1181641])),
    (0xe314, 0xe314, icon_of([1.0, 0.7382812, 0.0, 0.0195312])),
    (0xe315, 0xe315, icon_of([1.0, 0.6787109, 0.0, 0.1357422])),
    (0xe316, 0xe316, icon_of([1.0, 0.7480469, 0.0, 0.0097656])),
    (0xe317, 0xe317, icon_of([1.0, 0.7529297, 0.0, 0.0048828])),
    (0xe318, 0xe318, icon_of([1.0, 0.7314453, 0.0, 0.0263672])),
    (0xe319, 0xe319, icon_of([1.0, 0.7402344, 0.0, 0.0195312])),
    (0xe31a, 0xe31a, icon_of([1.0, 0.7294922, 0.0, 0.0283203])),
    (0xe31b, 0xe31b, icon_of([1.0, 0.6074219, 0.0, 0.1503906])),
    (0xe31c, 0xe31c, icon_of([1.0, 0.7363281, 0.0, 0.0224609])),
    (0xe31d, 0xe31d, icon_of([1.0, 0.7460938, 0.0, 0.0126953])),
    (0xe31e, 0xe31e, icon_of([1.0, 0.2675781, 0.0, 0.3310547])),
    (0xe31f, 0xe31f, icon_of([1.0, 0.7363281, 0.0, 0.0986328])),
    (0xe320, 0xe320, icon_of([1.0, 0.7177734, 0.0, 0.1171875])),
    (0xe321, 0xe321, icon_of([1.0, 0.8085938, 0.0, 0.0253906])),
    (0xe322, 0xe322, icon_of([1.0, 0.7509766, 0.0, 0.0839844])),
    (0xe323, 0xe323, icon_of([1.0, 0.828125, 0.0, 0.0097656])),
    (0xe324, 0xe324, icon_of([1.0, 0.8349609, 0.0, 0.0])),
    (0xe325, 0xe325, icon_of([1.0, 0.8154297, 0.0, 0.0214844])),
    (0xe326, 0xe326, icon_of([1.0, 0.8144531, 0.0, 0.0195312])),
    (0xe327, 0xe327, icon_of([1.0, 0.8076172, 0.0, 0.0273438])),
    (0xe328, 0xe328, icon_of([1.0, 0.6845703, 0.0, 0.1503906])),
    (0xe329, 0xe329, icon_of([1.0, 0.8173828, 0.0, 0.0175781])),
    (0xe32a, 0xe32a, icon_of([1.0, 0.8105469, 0.0, 0.0263672])),
    (0xe32b, 0xe32b, icon_of([1.0, 0.5175781, 0.0, 0.2421875])),
    (0xe32c, 0xe32c, icon_of([1.0, 0.6992188, 0.0, 0.1005859])),
    (0xe32d, 0xe32d, icon_of([1.0, 0.6787109, 0.0, 0.1201172])),
    (0xe32e, 0xe32e, icon_of([1.0, 0.5654297, 0.0, 0.2324219])),
    (0xe32f, 0xe32f, icon_of([1.0, 0.7714844, 0.0, 0.0273438])),
    (0xe330, 0xe330, icon_of([1.0, 0.7148438, 0.0, 0.0830078])),
    (0xe331, 0xe331, icon_of([1.0, 0.7919922, 0.0, 0.0097656])),
    (0xe332, 0xe332, icon_of([1.0, 0.7871094, 0.0, 0.0126953])),
    (0xe333, 0xe333, icon_of([1.0, 0.7714844, 0.0, 0.0263672])),
    (0xe334, 0xe334, icon_of([1.0, 0.7773438, 0.0, 0.0195312])),
    (0xe335, 0xe335, icon_of([1.0, 0.7714844, 0.0, 0.0283203])),
    (0xe336, 0xe336, icon_of([1.0, 0.6503906, 0.0, 0.1503906])),
    (0xe337, 0xe337, icon_of([1.0, 0.7753906, 0.0, 0.0234375])),
    (0xe338, 0xe338, icon_of([1.0, 0.7792969, 0.0, 0.0185547])),
    (0xe339, 0xe339, icon_of([1.0, 0.8445946, 0.0, 0.0])),
    (0xe33a, 0xe33a, icon_of([1.0, 0.5283203, 0.0, 0.2324219])),
    (0xe33b, 0xe33b, icon_of([1.0, 0.5449219, 0.0, 0.2148438])),
    (0xe33c, 0xe33d, icon_of([1.0, 0.5273438, 0.0, 0.2324219])),
    (0xe33e, 0xe33e, icon_of([1.0, 0.3293919, 0.0, 0.6706081])),
    (0xe33f, 0xe33f, icon_of([1.0, 0.52, 0.0, 0.2707692])),
    (0xe340, 0xe340, icon_of([1.0, 0.8307692, 0.0, 0.0861538])),
    (0xe341, 0xe341, icon_of([1.0, 0.8327703, 0.0, 0.0050676])),
    (0xe342, 0xe343, ICON),
    (0xe344, 0xe344, icon_of([1.0, 0.5307692, 0.0, 0.2092308])),
    (0xe345, 0xe345, icon_of([1.0, 0.5332113, 0.0, 0.2040934])),
    (0xe346, 0xe346, ICON),
    (0xe347, 0xe347, icon_of([1.0, 0.8307692, 0.0, 0.1246154])),
    (0xe348, 0xe348, ICON),
    (0xe349, 0xe349, icon_of([1.0, 0.5307967, 0.0, 0.2615385])),
    (0xe34a, 0xe34b, ICON),
    (0xe34c, 0xe34c, icon_of([1.0, 0.8659995, 0.0, 0.1340005])),
    (0xe34d, 0xe34d, icon_of([1.0, 0.9890164, 0.0, 0.0002441])),
    (0xe34e, 0xe34e, ICON),
    (0xe34f, 0xe34f, icon_of([1.0, 0.5751953, 0.0, 0.1142578])),
    (0xe350, 0xe350, ICON),
    (0xe351, 0xe351, icon_of([1.0, 0.6533203, 0.0, 0.1328125])),
    (0xe352, 0xe352, icon_of([1.0, 0.5215385, 0.0, 0.2846154])),
    (0xe353, 0xe353, icon_of([1.0, 0.8308013, 0.0, 0.1230449])),
    (0xe354, 0xe356, icon_of([1.0, 0.9935233, 0.0, 0.0025907])),
    (0xe357, 0xe357, icon_of([1.0, 0.996114, 0.0, 0.0])),
    (0xe358, 0xe359, icon_of([1.0, 0.9935233, 0.0, 0.0025907])),
    (0xe35a, 0xe35a, icon_of([1.0, 0.9935233, 0.0, 0.0012953])),
    (0xe35b, 0xe35b, icon_of([1.0, 0.9987047, 0.0, 0.0012953])),
    (0xe35c, 0xe35d, ICON),
    (0xe35e, 0xe35e, icon_of([1.0, 0.7294922, 0.0, 0.0283203])),
    (0xe35f, 0xe35f, icon_of([1.0, 0.9648438, 0.0, 0.0302734])),
    (0xe360, 0xe360, icon_of([1.0, 0.7695312, 0.0, 0.0302734])),
    (0xe361, 0xe361, icon_of([1.0, 0.8076172, 0.0, 0.0273438])),
    (0xe362, 0xe362, icon_of([1.0, 0.9902344, 0.0, 0.0097656])),
    (0xe363, 0xe363, icon_of([1.0, 0.7900391, 0.0, 0.0097656])),
    (0xe364, 0xe364, icon_of([1.0, 0.8251953, 0.0, 0.0097656])),
    (0xe365, 0xe365, icon_of([1.0, 0.9833984, 0.0, 0.0166016])),
    (0xe366, 0xe366, icon_of([1.0, 0.7832031, 0.0, 0.0166016])),
    (0xe367, 0xe367, icon_of([1.0, 0.8173828, 0.0, 0.0175781])),
    (0xe368, 0xe368, ICON),
    (0xe369, 0xe369, icon_of([1.0, 0.4902344, 0.0, 0.2548828])),
    (0xe36a, 0xe36a, ICON),
    (0xe36b, 0xe36b, icon_of([1.0, 0.9333659, 0.0, 0.0266048])),
    (0xe36c, 0xe36c, icon_of([1.0, 0.7076172, 0.0, 0.1083984])),
    (0xe36d, 0xe36d, icon_of([1.0, 0.8427734, 0.0, 0.0625])),
    (0xe36e, 0xe36e, icon_of([1.0, 0.7529721, 0.0, 0.0956607])),
    (0xe36f, 0xe36f, icon_of([1.0, 0.6835938, 0.0, 0.125])),
    (0xe370, 0xe370, icon_of([1.0, 0.8642578, 0.0, 0.0625])),
    (0xe371, 0xe371, icon_of([1.0, 0.6103516, 0.0, 0.1933594])),
    (0xe372, 0xe372, icon_of([1.0, 0.7949219, 0.0, 0.0576172])),
    (0xe373, 0xe373, icon_of([1.0, 0.8652344, 0.0, 0.0058594])),
    (0xe374, 0xe374, icon_of([1.0, 0.3154297, 0.0, 0.2861328])),
    (0xe375, 0xe375, icon_of([1.0, 0.6772461, 0.0, 0.1303711])),
    (0xe376, 0xe376, icon_of([1.0, 0.6992188, 0.0, 0.1337891])),
    (0xe377, 0xe377, icon_of([1.0, 0.7314453, 0.0, 0.1552734])),
    (0xe378, 0xe378, icon_of([1.0, 0.7314453, 0.0, 0.1542969])),
    (0xe379, 0xe379, icon_of([1.0, 0.5751953, 0.0, 0.1826172])),
    (0xe37a, 0xe37a, icon_of([1.0, 0.5263672, 0.0, 0.2285156])),
    (0xe37b, 0xe37b, icon_of([1.0, 0.5751953, 0.0, 0.1835938])),
    (0xe37c, 0xe37c, ICON),
    (0xe37d, 0xe37d, icon_of([1.0, 0.9003906, 0.0, 0.0957031])),
    (0xe37e, 0xe37e, icon_of([1.0, 0.6015625, 0.0, 0.2324219])),
    (0xe37f, 0xe37f, icon_of([1.0, 0.52, 0.0, 0.2784615])),
    (0xe380, 0xe380, icon_of([1.0, 0.52, 0.0, 0.2630769])),
    (0xe381, 0xe38d, ICON),
    (
        0xe38e,
        0xe391,
        icon_of([0.4990253, 0.9987013, 0.4996751, 0.0]),
    ),
    (
        0xe392,
        0xe393,
        icon_of([0.4996751, 0.9987013, 0.4990253, 0.0]),
    ),
    (
        0xe394,
        0xe394,
        icon_of([0.4990253, 0.9987013, 0.4996751, 0.0]),
    ),
    (
        0xe395,
        0xe395,
        icon_of([0.5471085, 0.9987013, 0.4515919, 0.0]),
    ),
    (
        0xe396,
        0xe396,
        icon_of([0.5945419, 0.9987013, 0.4041585, 0.0]),
    ),
    (0xe397, 0xe397, icon_of([0.6426251, 1.0, 0.3573749, 0.0])),
    (0xe398, 0xe398, icon_of([0.6900585, 1.0, 0.3099415, 0.0])),
    (0xe399, 0xe399, icon_of([0.7381417, 1.0, 0.2618583, 0.0])),
    (0xe39a, 0xe39a, icon_of([0.785575, 1.0, 0.214425, 0.0])),
    (0xe39b, 0xe39b, icon_of([0.9987005, 0.9987013, 0.0, 0.0])),
    (0xe39c, 0xe39c, icon_of([0.8323587, 0.9935065, 0.0, 0.0])),
    (0xe39d, 0xe39d, icon_of([0.785575, 0.9948052, 0.0, 0.0])),
    (0xe39e, 0xe39e, icon_of([0.7381417, 0.9961039, 0.0, 0.0])),
    (0xe39f, 0xe39f, icon_of([0.6907083, 0.9961039, 0.0, 0.0])),
    (0xe3a0, 0xe3a0, icon_of([0.6426251, 0.9961039, 0.0, 0.0])),
    (0xe3a1, 0xe3a1, icon_of([0.5945419, 0.9974026, 0.0, 0.0])),
    (0xe3a2, 0xe3a3, icon_of([0.4990253, 0.9987013, 0.0, 0.0])),
    (0xe3a4, 0xe3a4, icon_of([0.4996751, 0.9987013, 0.0, 0.0])),
    (0xe3a5, 0xe3a5, icon_of([0.4990253, 0.9987013, 0.0, 0.0])),
    (0xe3a6, 0xe3a6, icon_of([0.4996751, 0.9987013, 0.0, 0.0])),
    (0xe3a7, 0xe3a8, icon_of([0.4990253, 0.9987013, 0.0, 0.0])),
    (0xe3a9, 0xe3a9, icon_of([1.0, 0.996114, 0.0, 0.0])),
    (0xe3aa, 0xe3aa, icon_of([1.0, 0.9902344, 0.0, 0.0078125])),
    (0xe3ab, 0xe3ab, icon_of([1.0, 0.7900391, 0.0, 0.0058594])),
    (0xe3ac, 0xe3ac, icon_of([1.0, 0.8251953, 0.0, 0.0078125])),
    (0xe3ad, 0xe3ad, icon_of([1.0, 0.7519531, 0.0, 0.0068359])),
    (0xe3ae, 0xe3ae, icon_of([1.0, 0.6152344, 0.0, 0.2324219])),
    (0xe3af, 0xe3af, icon_of([1.0, 0.9986072, 0.0, 0.0013928])),
    (0xe3b0, 0xe3b2, icon_of([1.0, 0.9958217, 0.0, 0.0041783])),
    (0xe3b3, 0xe3b3, icon_of([1.0, 0.9986072, 0.0, 0.0013928])),
    (0xe3b4, 0xe3b4, ICON),
    (0xe3b5, 0xe3bb, icon_of([1.0, 0.9986072, 0.0, 0.0013928])),
    (0xe3bc, 0xe3c0, ICON),
    (0xe3c1, 0xe3c1, icon_of([1.0, 0.6590188, 0.0, 0.1349768])),
    (0xe3c2, 0xe3c2, icon_of([1.0, 0.7939956, 0.0, 0.0])),
    (0xe3c3, 0xe3e3, ICON),
    (0xe5fa, 0xe6b8, ICON),
    (0xe700, 0xe8ef, ICON),
    (0xea60, 0xea60, ICON),
    (
        0xea61,
        0xea61,
        icon_of([0.7513021, 0.9291573, 0.0846354, 0.0708427]),
    ),
    (0xea62, 0xea7c, ICON),
    (
        0xea7d,
        0xea7d,
        icon_of([0.8394855, 0.8751387, 0.0917226, 0.0416204]),
    ),
    (0xea7e, 0xea88, ICON),
    (0xea8a, 0xea8c, ICON),
    (0xea8f, 0xea98, ICON),
    (
        0xea99,
        0xea99,
        icon_of([0.9395973, 0.4778024, 0.0302013, 0.22697]),
    ),
    (
        0xea9a,
        0xea9a,
        icon_of([0.7673378, 0.8523862, 0.1526846, 0.0754717]),
    ),
    (
        0xea9b,
        0xea9b,
        icon_of([0.8590604, 0.7613762, 0.0721477, 0.0871254]),
    ),
    (
        0xea9c,
        0xea9c,
        icon_of([0.8590604, 0.7574917, 0.0721477, 0.0832408]),
    ),
    (
        0xea9d,
        0xea9d,
        icon_of([0.4082774, 0.5077691, 0.2863535, 0.2763596]),
    ),
    (
        0xea9e,
        0xea9f,
        icon_of([0.511745, 0.4051054, 0.2136465, 0.3068812]),
    ),
    (
        0xeaa0,
        0xeaa0,
        icon_of([0.4082774, 0.5077691, 0.2863535, 0.2763596]),
    ),
    (
        0xeaa1,
        0xeaa1,
        icon_of([0.7673378, 0.8523862, 0.1526846, 0.0754717]),
    ),
    (
        0xeaa2,
        0xeaa2,
        icon_of([0.8061117, 0.9438247, 0.0679663, 0.0147524]),
    ),
    (0xeaa3, 0xeab3, ICON),
    (
        0xeab4,
        0xeab4,
        icon_of([0.9945483, 0.5264798, 0.0, 0.2024922]),
    ),
    (
        0xeab5,
        0xeab5,
        icon_of([0.5264798, 0.9945483, 0.2024922, 0.0054517]),
    ),
    (
        0xeab6,
        0xeab6,
        icon_of([0.5264798, 0.9945483, 0.271028, 0.0]),
    ),
    (
        0xeab7,
        0xeab7,
        icon_of([0.9945483, 0.5264798, 0.0054517, 0.271028]),
    ),
    (0xeab8, 0xeac7, ICON),
    (0xeac9, 0xeac9, ICON),
    (0xeacc, 0xead3, ICON),
    (0xead4, 0xead5, icon_of([0.7069825, 1.0, 0.1483791, 0.0])),
    (0xead6, 0xead6, icon_of([1.0, 0.8780761, 0.0, 0.0687919])),
    (0xead7, 0xeb09, ICON),
    (0xeb0b, 0xeb42, ICON),
    (
        0xeb43,
        0xeb43,
        icon_of([0.7335766, 0.9996188, 0.1991658, 0.0003812]),
    ),
    (0xeb44, 0xeb4e, ICON),
    (0xeb50, 0xeb6d, ICON),
    (0xeb6e, 0xeb6e, icon_of([1.0, 0.4954604, 0.0, 0.2522698])),
    (0xeb6f, 0xeb6f, icon_of([0.4973958, 1.0, 0.249349, 0.0])),
    (
        0xeb70,
        0xeb70,
        icon_of([0.4973958, 0.9961089, 0.249349, 0.0038911]),
    ),
    (0xeb71, 0xeb71, icon_of([1.0, 0.4954604, 0.0, 0.2522698])),
    (0xeb72, 0xeb89, ICON),
    (
        0xeb8a,
        0xeb8a,
        icon_of([0.3468835, 0.3353616, 0.2642276, 0.3313051]),
    ),
    (0xeb8b, 0xeb99, ICON),
    (
        0xeb9a,
        0xeb9a,
        icon_of([0.874078, 0.9438247, 0.0679663, 0.0147524]),
    ),
    (0xeb9b, 0xebd4, ICON),
    (
        0xebd5,
        0xebd5,
        icon_of([0.9322211, 0.9318898, 0.0, 0.0681102]),
    ),
    (0xebd6, 0xebd6, icon_of([1.0, 0.9996446, 0.0, 0.0003554])),
    (0xebd7, 0xec06, ICON),
    (
        0xec07,
        0xec07,
        icon_of([0.3495911, 0.3355179, 0.2615336, 0.3311487]),
    ),
    (0xec08, 0xec0a, ICON),
    (
        0xec0b,
        0xec0b,
        icon_of([0.9327424, 0.9996188, 0.0, 0.0003812]),
    ),
    (0xec0c, 0xec0c, icon_of([0.8008342, 1.0, 0.1991658, 0.0])),
    (0xec0d, 0xec1e, ICON),
    (0xed00, 0xedff, ICON),
    (
        0xee00,
        0xee00,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .padded(-0.005, -0.025)
            .within([0.8681172, 0.8626692, 0.1314387, 0.0686654]),
    ),
    (
        0xee01,
        0xee01,
        STRETCH
            .in_one_cell()
            .padded(-0.005, -0.05)
            .within([1.0, 0.8626692, 0.0, 0.0686654]),
    ),
    (
        0xee02,
        0xee02,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .padded(-0.005, -0.025)
            .within([0.8685613, 0.8626692, 0.0, 0.0686654]),
    ),
    (
        0xee03,
        0xee03,
        STRETCH
            .against_the_right()
            .in_one_cell()
            .padded(-0.005, -0.025)
            .within([0.8681172, 0.8626692, 0.1314387, 0.0686654]),
    ),
    (
        0xee04,
        0xee04,
        STRETCH
            .in_one_cell()
            .padded(-0.005, -0.05)
            .within([1.0, 0.8626692, 0.0, 0.0686654]),
    ),
    (
        0xee05,
        0xee05,
        STRETCH
            .against_the_left()
            .in_one_cell()
            .padded(-0.005, -0.025)
            .within([0.8685613, 0.8626692, 0.0, 0.0686654]),
    ),
    (
        0xee06,
        0xee06,
        COVER
            .in_one_cell()
            .padded(0.015, 0.015)
            .within([0.7059416, 0.2234524, 0.1470292, 0.7765476]),
    ),
    (
        0xee07,
        0xee07,
        COVER
            .in_one_cell()
            .padded(0.015, 0.015)
            .within([0.5, 0.7498742, 0.5, 0.2501258]),
    ),
    (
        0xee08,
        0xee08,
        COVER
            .in_one_cell()
            .padded(0.015, 0.015)
            .within([0.6299094, 0.8535481, 0.3700906, 0.0]),
    ),
    (
        0xee09,
        0xee09,
        COVER
            .in_one_cell()
            .padded(0.015, 0.015)
            .within([1.0, 0.4997484, 0.0, 0.0]),
    ),
    (
        0xee0a,
        0xee0a,
        COVER
            .in_one_cell()
            .padded(0.015, 0.015)
            .within([0.6299094, 0.8535481, 0.0, 0.0]),
    ),
    (
        0xee0b,
        0xee0b,
        COVER
            .in_one_cell()
            .padded(0.015, 0.015)
            .within([0.5, 0.7498742, 0.0, 0.2501258]),
    ),
    (0xee0c, 0xefce, ICON),
    (0xf000, 0xf004, ICON),
    (0xf005, 0xf005, icon_of([1.0, 0.9999664, 0.0, 3.36e-05])),
    (0xf006, 0xf025, ICON),
    (0xf026, 0xf027, icon_of([1.0, 0.9786184, 0.0, 0.0103951])),
    (0xf028, 0xf02a, ICON),
    (0xf02b, 0xf02b, icon_of([1.0, 0.9758053, 0.0, 0.0238869])),
    (0xf02c, 0xf030, ICON),
    (0xf031, 0xf033, icon_of([1.0, 0.9987923, 0.0, 0.0006039])),
    (0xf034, 0xf034, ICON),
    (0xf035, 0xf035, icon_of([1.0, 0.9989936, 0.0, 0.0004026])),
    (0xf036, 0xf043, ICON),
    (0xf044, 0xf044, icon_of([1.0, 0.9925926, 0.0, 0.0])),
    (0xf045, 0xf045, ICON),
    (0xf046, 0xf046, icon_of([1.0, 0.8751323, 0.0, 0.0624339])),
    (0xf047, 0xf047, ICON),
    (0xf048, 0xf048, icon_of([1.0, 0.8577707, 0.0, 0.0711893])),
    (0xf049, 0xf049, icon_of([1.0, 0.8579451, 0.0, 0.0710149])),
    (0xf04a, 0xf04a, icon_of([1.0, 0.8577707, 0.0, 0.0711893])),
    (0xf04b, 0xf04b, icon_of([1.0, 0.9997041, 0.0, 0.0002959])),
    (0xf04c, 0xf04d, icon_of([1.0, 0.857294, 0.0, 0.0713404])),
    (0xf04e, 0xf04e, icon_of([1.0, 0.8577707, 0.0, 0.0711893])),
    (0xf04f, 0xf04f, icon_of([1.0, 0.7138835, 0.0, 0.1433479])),
    (0xf050, 0xf050, icon_of([1.0, 0.8579451, 0.0, 0.0710149])),
    (0xf051, 0xf051, icon_of([1.0, 0.8577707, 0.0, 0.0711893])),
    (0xf052, 0xf052, icon_of([1.0, 0.9999748, 0.0, 0.0])),
    (0xf053, 0xf05f, ICON),
    (0xf060, 0xf061, icon_of([1.0, 0.8567976, 0.0, 0.0719033])),
    (0xf062, 0xf062, ICON),
    (0xf063, 0xf063, icon_of([1.0, 0.9987915, 0.0, 0.0006042])),
    (0xf064, 0xf076, ICON),
    (0xf077, 0xf077, icon_of([1.0, 0.5700483, 0.0, 0.2862319])),
    (0xf078, 0xf078, icon_of([1.0, 0.5700483, 0.0, 0.1437198])),
    (0xf079, 0xf07d, ICON),
    (0xf07e, 0xf07e, icon_of([1.0, 0.4989429, 0.0, 0.2505285])),
    (0xf07f, 0xf088, ICON),
    (0xf089, 0xf089, icon_of([1.0, 0.9998489, 0.0, 0.0001511])),
    (0xf08a, 0xf0a3, ICON),
    (0xf0a4, 0xf0a5, icon_of([1.0, 0.7502646, 0.0, 0.1248677])),
    (0xf0a6, 0xf0d6, ICON),
    (0xf0d7, 0xf0d7, icon_of([1.0, 0.4281401, 0.0, 0.205314])),
    (0xf0d8, 0xf0d8, icon_of([1.0, 0.4281401, 0.0, 0.3472222])),
    (0xf0d9, 0xf0d9, icon_of([1.0, 0.7140772, 0.0, 0.1333463])),
    (0xf0da, 0xf0da, icon_of([1.0, 0.7140396, 0.0, 0.1333839])),
    (0xf0db, 0xf0db, ICON),
    (0xf0dc, 0xf0dc, ICON.at_its_own_level()),
    (
        0xf0dd,
        0xf0dd,
        ICON.at_its_own_level()
            .within([1.0, 0.4275362, 0.0, 0.0012077]),
    ),
    (
        0xf0de,
        0xf0de,
        ICON.at_its_own_level()
            .within([1.0, 0.428744, 0.0, 0.571256]),
    ),
    (0xf0df, 0xf0ff, ICON),
    (0xf100, 0xf101, icon_of([1.0, 0.8573156, 0.0, 0.0713422])),
    (0xf102, 0xf102, icon_of([1.0, 0.9286578, 0.0, 0.0713422])),
    (0xf103, 0xf103, icon_of([1.0, 0.9286578, 0.0, 0.0])),
    (0xf104, 0xf105, icon_of([1.0, 0.8573156, 0.0, 0.0713422])),
    (0xf106, 0xf107, icon_of([1.0, 0.5, 0.0, 0.2853688])),
    (0xf108, 0xf12f, ICON),
    (0xf130, 0xf130, icon_of([1.0, 0.9998603, 0.0, 0.0])),
    (0xf131, 0xf140, ICON),
    (0xf141, 0xf141, icon_of([1.0, 0.2593985, 0.0, 0.3696742])),
    (0xf142, 0xf152, ICON),
    (0xf153, 0xf154, icon_of([1.0, 0.8751323, 0.0, 0.0624339])),
    (0xf155, 0xf155, ICON),
    (0xf156, 0xf156, icon_of([1.0, 0.8752505, 0.0, 0.0623156])),
    (0xf157, 0xf157, icon_of([1.0, 0.8756469, 0.0, 0.0624339])),
    (0xf158, 0xf158, icon_of([1.0, 0.8751323, 0.0, 0.0624339])),
    (0xf159, 0xf159, icon_of([1.0, 0.8756068, 0.0, 0.0623492])),
    (0xf15a, 0xf174, ICON),
    (0xf175, 0xf175, icon_of([1.0, 0.9989424, 0.0, 0.0005288])),
    (0xf176, 0xf176, ICON),
    (0xf177, 0xf178, icon_of([1.0, 0.6250661, 0.0, 0.1877314])),
    (0xf179, 0xf181, ICON),
    (0xf182, 0xf182, icon_of([0.9998047, 1.0, 0.0, 0.0])),
    (0xf183, 0xf220, ICON),
    (0xf221, 0xf221, icon_of([1.0, 0.9994855, 0.0, 0.0])),
    (0xf222, 0xf222, icon_of([1.0, 0.874682, 0.0, 0.0624017])),
    (0xf223, 0xf223, ICON),
    (0xf224, 0xf226, icon_of([1.0, 0.9994855, 0.0, 0.0])),
    (0xf227, 0xf227, icon_of([1.0, 0.874682, 0.0, 0.0624017])),
    (0xf228, 0xf228, icon_of([1.0, 0.9994855, 0.0, 0.0])),
    (0xf229, 0xf229, icon_of([1.0, 0.9370837, 0.0, 0.0624017])),
    (0xf22a, 0xf22a, icon_of([1.0, 0.9994855, 0.0, 0.0])),
    (0xf22b, 0xf22b, icon_of([1.0, 0.6874768, 0.0, 0.1560043])),
    (0xf22c, 0xf22c, icon_of([1.0, 0.9994855, 0.0, 0.0])),
    (0xf22d, 0xf22d, icon_of([1.0, 0.6874768, 0.0, 0.1560043])),
    (0xf22e, 0xf254, ICON),
    (0xf255, 0xf256, icon_of([1.0, 0.9993998, 0.0, 0.0])),
    (0xf257, 0xf257, icon_of([1.0, 0.7810124, 0.0, 0.0935946])),
    (0xf258, 0xf258, icon_of([1.0, 0.7498142, 0.0, 0.1247928])),
    (0xf259, 0xf259, ICON),
    (0xf25a, 0xf25a, icon_of([1.0, 0.9993998, 0.0, 0.0])),
    (0xf25b, 0xf25b, icon_of([1.0, 0.9975006, 0.0, 0.0])),
    (0xf25c, 0xf381, ICON),
    (0xf400, 0xf415, ICON),
    (0xf416, 0xf416, icon_of([1.0, 0.6090604, 0.0, 0.2119687])),
    (0xf417, 0xf423, ICON),
    (
        0xf424,
        0xf424,
        icon_of([0.5019531, 0.5755034, 0.2480469, 0.2108501]),
    ),
    (0xf425, 0xf430, ICON),
    (
        0xf431,
        0xf431,
        icon_of([0.6240234, 0.7695749, 0.203125, 0.1420582]),
    ),
    (
        0xf432,
        0xf432,
        icon_of([0.671875, 0.7147651, 0.1875, 0.1610738]),
    ),
    (
        0xf433,
        0xf433,
        icon_of([0.6240234, 0.7695749, 0.2041016, 0.0883669]),
    ),
    (
        0xf434,
        0xf434,
        icon_of([0.671875, 0.7147651, 0.140625, 0.1599553]),
    ),
    (0xf435, 0xf437, ICON),
    (
        0xf438,
        0xf438,
        icon_of([0.2436523, 0.4560547, 0.3813477, 0.2719727]),
    ),
    (0xf439, 0xf43d, ICON),
    (
        0xf43e,
        0xf43e,
        icon_of([0.5029297, 0.5755034, 0.25, 0.2136465]),
    ),
    (0xf43f, 0xf442, ICON),
    (0xf443, 0xf443, icon_of([0.75, 1.0, 0.125, 0.0])),
    (0xf444, 0xf445, icon_of([0.5, 0.5, 0.25, 0.25])),
    (0xf446, 0xf449, ICON),
    (
        0xf44a,
        0xf44a,
        icon_of([0.2436523, 0.4560547, 0.375, 0.2719727]),
    ),
    (
        0xf44b,
        0xf44b,
        icon_of([0.4560547, 0.2436523, 0.2719727, 0.3188477]),
    ),
    (0xf44c, 0xf45b, ICON),
    (
        0xf45c,
        0xf45c,
        icon_of([0.5019531, 0.5749441, 0.2480469, 0.2114094]),
    ),
    (0xf45d, 0xf45f, ICON),
    (
        0xf460,
        0xf460,
        icon_of([0.359375, 0.6240234, 0.375, 0.1884766]),
    ),
    (
        0xf461,
        0xf461,
        icon_of([0.6237817, 0.9988852, 0.1881092, 0.0]),
    ),
    (0xf462, 0xf466, ICON),
    (
        0xf467,
        0xf467,
        icon_of([0.5639648, 0.5649414, 0.21875, 0.2177734]),
    ),
    (0xf468, 0xf46b, ICON),
    (
        0xf46c,
        0xf46c,
        icon_of([0.5039062, 0.5771812, 0.2490234, 0.2091723]),
    ),
    (0xf46d, 0xf46f, ICON),
    (
        0xf470,
        0xf470,
        icon_of([0.9926758, 0.269043, 0.0, 0.6865234]),
    ),
    (0xf471, 0xf475, ICON),
    (0xf476, 0xf476, icon_of([0.8732326, 1.0, 0.0633837, 0.0])),
    (0xf477, 0xf479, ICON),
    (
        0xf47a,
        0xf47a,
        icon_of([0.584308, 0.9509476, 0.2066277, 0.0234114]),
    ),
    (0xf47b, 0xf47c, icon_of([0.625, 0.359375, 0.1875, 0.328125])),
    (
        0xf47d,
        0xf47d,
        icon_of([0.359375, 0.6240234, 0.265625, 0.1875]),
    ),
    (
        0xf47e,
        0xf47e,
        icon_of([0.4560547, 0.2436523, 0.2719727, 0.375]),
    ),
    (0xf47f, 0xf48a, ICON),
    (0xf48b, 0xf48b, icon_of([0.71875, 0.09375, 0.125, 0.46875])),
    (0xf48c, 0xf492, ICON),
    (
        0xf493,
        0xf493,
        icon_of([0.831384, 0.9509476, 0.084308, 0.0234114]),
    ),
    (0xf494, 0xf499, ICON),
    (0xf49a, 0xf49a, icon_of([0.872745, 1.0, 0.0633837, 0.0])),
    (0xf49b, 0xf4c2, ICON),
    (0xf4c3, 0xf4c3, icon_of([0.5, 0.5, 0.25, 0.25])),
    (0xf4c4, 0xf4ee, ICON),
    (0xf4ef, 0xf4ef, icon_of([0.7142857, 1.0, 0.1428571, 0.0])),
    (
        0xf4f0,
        0xf4f0,
        icon_of([0.9642857, 0.7407407, 0.0, 0.1111111]),
    ),
    (
        0xf4f1,
        0xf4f1,
        icon_of([0.9642857, 0.7407407, 0.0357143, 0.1111111]),
    ),
    (0xf4f2, 0xf4f2, icon_of([0.7142857, 1.0, 0.1428571, 0.0])),
    (0xf4f3, 0xf51c, ICON),
    (0xf51d, 0xf51d, icon_of([0.5, 0.5, 0.25, 0.25])),
    (0xf51e, 0xf533, ICON),
    (0xf0001, 0xf1af0, ICON),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_characters_ghostty_lists_have_a_rule() {
        let has_rule =
            |code_point| char::from_u32(code_point).is_some_and(|it| nerd_font_rule(it).is_some());

        let listed = (0..=0x10ffff).filter(|it| has_rule(*it)).count();

        assert_eq!(listed, 10410);
        for (code_point, is_listed) in [
            (0x41, false),
            (0x30a2, false),
            (0x2630, true),
            (0xe00a, true),
            (0xe00b, false),
            (0xf1af0, true),
            (0xf1af1, false),
        ] {
            assert_eq!(has_rule(code_point), is_listed, "{code_point:x}");
        }
    }
}
