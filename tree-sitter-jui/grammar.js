/**
 * @file Tree-sitter grammar for JUI (.jui) single-file components
 * @license MIT
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

module.exports = grammar({
  name: 'jui',

  extras: $ => [
    /\s+/,
  ],

  externals: $ => [
    $.raw_expression,
    $._each_iterable,
    $._paren_expression,
    $._script_raw_text,
    $._style_raw_text,
    $.text,
    $._error_sentinel,
  ],

  rules: {
    document: $ => repeat($._node),

    _node: $ => choice(
      $.script_element,
      $.style_element,
      $.element,
      $.if_block,
      $.each_block,
      $.key_block,
      $.interpolation,
      $.comment,
      $.text,
    ),

    script_element: $ => seq(
      alias($._script_start_tag, $.start_tag),
      optional(alias($._script_raw_text, $.raw_text)),
      alias($._script_end_tag, $.end_tag),
    ),

    _script_start_tag: $ => seq(
      '<',
      field('name', alias($._script_tag_name, $.tag_name)),
      repeat($.attribute),
      '>',
    ),

    _script_end_tag: $ => seq(
      '</',
      field('name', alias($._script_tag_name, $.tag_name)),
      '>',
    ),

    _script_tag_name: _ => choice('script', 'SCRIPT'),

    style_element: $ => seq(
      alias($._style_start_tag, $.start_tag),
      optional(alias($._style_raw_text, $.raw_text)),
      alias($._style_end_tag, $.end_tag),
    ),

    _style_start_tag: $ => seq(
      '<',
      field('name', alias($._style_tag_name, $.tag_name)),
      repeat($.attribute),
      '>',
    ),

    _style_end_tag: $ => seq(
      '</',
      field('name', alias($._style_tag_name, $.tag_name)),
      '>',
    ),

    _style_tag_name: _ => choice('style', 'STYLE'),

    element: $ => choice(
      seq(
        $.start_tag,
        repeat($._node),
        $.end_tag,
      ),
      $.self_closing_tag,
    ),

    start_tag: $ => seq(
      '<',
      field('name', $.tag_name),
      repeat($.attribute),
      '>',
    ),

    self_closing_tag: $ => seq(
      '<',
      field('name', $.tag_name),
      repeat($.attribute),
      '/>',
    ),

    end_tag: $ => seq(
      '</',
      field('name', $.tag_name),
      '>',
    ),

    tag_name: _ => /[A-Za-z][A-Za-z0-9_.:-]*/,

    attribute: $ => seq(
      field('name', $.attribute_name),
      optional(seq(
        '=',
        field('value', choice(
          $.quoted_attribute_value,
          $.expression,
        )),
      )),
    ),

    attribute_name: _ => /[^<>"'\/=\s{}]+/,

    quoted_attribute_value: $ => choice(
      seq(
        '"',
        optional(alias(token.immediate(/[^"]+/), $.attribute_value)),
        '"',
      ),
      seq(
        "'",
        optional(alias(token.immediate(/[^']+/), $.attribute_value)),
        "'",
      ),
    ),

    expression: $ => seq(
      '{',
      $.raw_expression,
      '}',
    ),

    interpolation: $ => seq(
      '{',
      $.raw_expression,
      '}',
    ),

    if_block: $ => seq(
      $.if_start,
      repeat($._node),
      repeat($.else_if_clause),
      optional($.else_clause),
      $.if_end,
    ),

    if_start: $ => seq(
      '{#if',
      field('condition', $.raw_expression),
      '}',
    ),

    else_if_clause: $ => seq(
      '{:else',
      'if',
      field('condition', $.raw_expression),
      '}',
      repeat($._node),
    ),

    else_clause: $ => seq(
      '{:else',
      '}',
      repeat($._node),
    ),

    if_end: $ => seq(
      '{/if',
      '}',
    ),

    each_block: $ => seq(
      $.each_start,
      repeat($._node),
      optional($.else_clause),
      $.each_end,
    ),

    each_start: $ => seq(
      '{#each',
      field('iterable', alias($._each_iterable, $.raw_expression)),
      'as',
      field('binding', $.identifier),
      optional(seq(',', field('index', $.identifier))),
      optional(seq('(', field('key', alias($._paren_expression, $.raw_expression)), ')')),
      '}',
    ),

    each_end: $ => seq(
      '{/each',
      '}',
    ),

    key_block: $ => seq(
      $.key_start,
      repeat($._node),
      $.key_end,
    ),

    key_start: $ => seq(
      '{#key',
      field('expression', $.raw_expression),
      '}',
    ),

    key_end: $ => seq(
      '{/key',
      '}',
    ),

    identifier: _ => /[A-Za-z_$][A-Za-z0-9_$]*/,

    comment: _ => token(seq(
      '<!--',
      /[^-]*(-+[^->][^-]*)*/,
      /-*-->/,
    )),
  },
});
