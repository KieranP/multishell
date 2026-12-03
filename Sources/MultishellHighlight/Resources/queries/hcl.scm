(comment) @comment

(block . (identifier) @type)

(attribute (identifier) @property)

(function_call (identifier) @function)

(get_attr (identifier) @property)

((variable_expr (identifier) @variable.builtin) . (get_attr)
  (#match? @variable.builtin "^(var|local|module|data|path|terraform|count|each|self)$"))

[(string_lit) (quoted_template) (heredoc_template)] @string

[(heredoc_start) (heredoc_identifier)] @keyword

[(template_interpolation) (template_directive)] @embedded

(template_literal) @string

[
  (template_interpolation_start)
  (template_interpolation_end)
  (template_directive_start)
  (template_directive_end)
  (strip_marker)
] @punctuation.special

(numeric_lit) @number

(bool_lit) @boolean

(null_lit) @constant.builtin

["for" "endfor" "in" "if" "else" "endif"] @keyword

[
  "(" ")" "[" "]" "{" "}"
  (block_start) (block_end) (object_start) (object_end) (tuple_start) (tuple_end)
] @punctuation.bracket

["." ".*" "," "[*]" ":" "=" "=>" "?" (ellipsis)] @punctuation.delimiter
