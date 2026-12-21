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
    $._render_callee,
    $._render_arg,
    $._const_expr,
    $._await_expr,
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
      $.await_block,
      $.key_block,
      $.snippet_block,
      $.render_tag,
      $.const_tag,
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

    await_block: $ => seq(
      $.await_start,
      repeat($._node),
      optional($.await_then_clause),
      optional($.await_catch_clause),
      $.await_end,
    ),

    await_start: $ => seq(
      '{#await',
      field('future', alias($._await_expr, $.raw_expression)),
      optional(choice(
        seq('then', field('then_binding', $.identifier)),
        seq('catch', field('catch_binding', $.identifier)),
      )),
      '}',
    ),

    await_then_clause: $ => seq(
      '{:then',
      field('binding', $.identifier),
      '}',
      repeat($._node),
    ),

    await_catch_clause: $ => seq(
      '{:catch',
      field('binding', $.identifier),
      '}',
      repeat($._node),
    ),

    await_end: $ => seq(
      '{/await',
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

    snippet_block: $ => seq(
      $.snippet_start,
      repeat($._node),
      $.snippet_end,
    ),

    snippet_start: $ => seq(
      '{#snippet',
      field('name', $.identifier),
      '(',
      optional(seq(
        $.snippet_param,
        repeat(seq(',', $.snippet_param)),
        optional(','),
      )),
      ')',
      '}',
    ),

    snippet_param: $ => seq(
      field('type', $.type),
      field('name', $.identifier),
    ),

    snippet_end: $ => seq(
      '{/snippet',
      '}',
    ),

    type: $ => seq(
      $.identifier,
      repeat(seq('.', $.identifier)),
      optional($.type_arguments),
      repeat(seq('[', ']')),
    ),

    type_arguments: $ => seq(
      '<',
      $.type,
      repeat(seq(',', $.type)),
      '>',
    ),

    render_tag: $ => seq(
      '{@render',
      field('callee', alias($._render_callee, $.raw_expression)),
      optional($.optional_chain),
      '(',
      optional(seq(
        field('argument', alias($._render_arg, $.raw_expression)),
        repeat(seq(',', field('argument', alias($._render_arg, $.raw_expression)))),
        optional(','),
      )),
      ')',
      '}',
    ),

    optional_chain: _ => '?.',

    const_tag: $ => seq(
      '{@const',
      field('type', $.type),
      field('name', $.identifier),
      '=',
      field('expr', alias($._const_expr, $.raw_expression)),
      optional(';'),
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
