; Tags and components
(tag_name) @tag

((tag_name) @type
  (#match? @type "^[A-Z]"))

; Raw injected blocks defer to injected language highlights
(raw_text) @none

; Attributes
(attribute_name) @tag.attribute

(quoted_attribute_value) @string

; Control flow blocks
[
  "{#if"
  "{:else"
  "if"
  "{/if"
  "{#key"
  "{/key"
] @keyword.conditional

[
  "{#each"
  "{/each"
] @keyword.repeat

"as" @keyword

(each_start
  binding: (identifier) @variable.parameter)

(each_start
  index: (identifier) @variable.parameter)

; Tag delimiters
[
  "<"
  ">"
  "</"
  "/>"
] @tag.delimiter

; Expression & block delimiters
[
  "{"
  "}"
  "("
  ")"
] @punctuation.special

[
  "="
  ","
] @punctuation.delimiter

; Comments
(comment) @comment
