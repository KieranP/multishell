(comment) @comment

(pattern) @string

[(pattern_char_escaped) (bracket_char_escaped)] @string.escape

[(directory_separator) (directory_separator_escaped)] @punctuation.delimiter

[
  (wildcard_char_single)
  (wildcard_chars)
  (wildcard_chars_allow_slash)
  (negation)
  (bracket_negation)
] @keyword

["[" "]" "[:" ":]"] @punctuation.bracket

(bracket_range "-" @punctuation.delimiter)

(bracket_char_class) @type
