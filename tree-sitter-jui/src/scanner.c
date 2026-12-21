#include "tree_sitter/parser.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum TokenType {
    RAW_EXPRESSION,
    EACH_ITERABLE,
    PAREN_EXPRESSION,
    RENDER_CALLEE,
    RENDER_ARG,
    CONST_EXPR,
    AWAIT_EXPR,
    SCRIPT_RAW_TEXT,
    STYLE_RAW_TEXT,
    TEXT,
    ERROR_SENTINEL,
};

static inline void advance(TSLexer *lexer) {
    lexer->advance(lexer, false);
}

static inline void skip(TSLexer *lexer) {
    lexer->advance(lexer, true);
}

static inline bool is_ws(int32_t c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\f' || c == '\v';
}

static inline bool is_ident_start(int32_t c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_' || c == '$';
}

static inline bool is_ident_char(int32_t c) {
    return is_ident_start(c) || (c >= '0' && c <= '9');
}

static bool scan_raw_text(
    TSLexer *lexer,
    const char *end_tag,
    size_t end_tag_len,
    enum TokenType result
) {
    bool has_content = false;
    lexer->result_symbol = result;
    lexer->mark_end(lexer);

    while (!lexer->eof(lexer)) {
        if (lexer->lookahead == '<') {
            // Mark end before '<' in case this begins the matching closing tag.
            lexer->mark_end(lexer);
            advance(lexer);
            if (lexer->lookahead == '/') {
                advance(lexer);
                size_t matched = 0;
                while (matched < end_tag_len && !lexer->eof(lexer)) {
                    int32_t c = lexer->lookahead;
                    if (c >= 'A' && c <= 'Z') {
                        c += ('a' - 'A');
                    }
                    if (c == (int32_t)end_tag[matched]) {
                        advance(lexer);
                        matched++;
                    } else {
                        break;
                    }
                }
                if (matched == end_tag_len &&
                    (lexer->lookahead == '>' || is_ws(lexer->lookahead))) {
                    return has_content;
                }
            }
            has_content = true;
            lexer->mark_end(lexer);
        } else {
            advance(lexer);
            has_content = true;
            lexer->mark_end(lexer);
        }
    }

    return has_content;
}

static bool scan_text(TSLexer *lexer) {
    if (lexer->eof(lexer) || lexer->lookahead == '<' || lexer->lookahead == '{') {
        return false;
    }

    bool has_non_ws = false;
    bool has_newline = false;
    bool has_any = false;

    while (!lexer->eof(lexer) && lexer->lookahead != '<' && lexer->lookahead != '{') {
        if (lexer->lookahead == '\n' || lexer->lookahead == '\r') {
            has_newline = true;
        } else if (!is_ws(lexer->lookahead)) {
            has_non_ws = true;
        }
        advance(lexer);
        has_any = true;
    }

    if (!has_any) {
        return false;
    }

    // Do not emit whitespace-only text nodes for indentation between tags or trailing EOF ws.
    if (!has_non_ws && (has_newline || lexer->eof(lexer))) {
        return false;
    }

    lexer->mark_end(lexer);
    lexer->result_symbol = TEXT;
    return true;
}

static void scan_string_or_text_block(TSLexer *lexer) {
    // Called when lexer->lookahead == '"'
    advance(lexer);
    if (lexer->lookahead == '"') {
        advance(lexer);
        if (lexer->lookahead == '"') {
            // Java text block: """ ... """
            advance(lexer);
            while (!lexer->eof(lexer)) {
                if (lexer->lookahead == '\\') {
                    advance(lexer);
                    if (!lexer->eof(lexer)) {
                        advance(lexer);
                    }
                } else if (lexer->lookahead == '"') {
                    advance(lexer);
                    if (lexer->lookahead == '"') {
                        advance(lexer);
                        if (lexer->lookahead == '"') {
                            advance(lexer);
                            return;
                        }
                    }
                } else {
                    advance(lexer);
                }
            }
            return;
        }
        // Empty string literal ""
        return;
    }

    // Regular Java string literal "..."
    while (!lexer->eof(lexer)) {
        if (lexer->lookahead == '\\') {
            advance(lexer);
            if (!lexer->eof(lexer)) {
                advance(lexer);
            }
        } else if (lexer->lookahead == '"') {
            advance(lexer);
            return;
        } else if (lexer->lookahead == '\n') {
            // Avoid consuming past an unterminated string literal
            return;
        } else {
            advance(lexer);
        }
    }
}

static void scan_char_literal(TSLexer *lexer) {
    // Called when lexer->lookahead == '\''
    advance(lexer);
    while (!lexer->eof(lexer)) {
        if (lexer->lookahead == '\\') {
            advance(lexer);
            if (!lexer->eof(lexer)) {
                advance(lexer);
            }
        } else if (lexer->lookahead == '\'') {
            advance(lexer);
            return;
        } else if (lexer->lookahead == '\n') {
            return;
        } else {
            advance(lexer);
        }
    }
}

static bool scan_expression(TSLexer *lexer, enum TokenType mode) {
    // Skip leading whitespace so the expression node span is cleanly trimmed.
    while (!lexer->eof(lexer) && is_ws(lexer->lookahead)) {
        skip(lexer);
    }

    if (lexer->eof(lexer)) {
        return false;
    }

    int brace_depth = 0;
    int paren_depth = 0;
    int bracket_depth = 0;
    bool has_content = false;
    bool preceded_by_ws = false;

    lexer->result_symbol = mode;
    lexer->mark_end(lexer);

    while (!lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;

        if (is_ws(c)) {
            advance(lexer);
            preceded_by_ws = true;
            continue;
        }

        // Stop before unbalanced closing '}'
        if (c == '}' && brace_depth == 0) {
            break;
        }

        // For each-block key expression: stop before unbalanced closing ')'
        if (mode == PAREN_EXPRESSION && c == ')' &&
            paren_depth == 0 && brace_depth == 0 && bracket_depth == 0) {
            break;
        }

        // Render tag callee: stop before top-level invocation '(' or optional chain '?.'
        if (mode == RENDER_CALLEE && brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) {
            if (c == '(') {
                break;
            }
            if (c == '?') {
                advance(lexer);
                if (lexer->lookahead == '.') {
                    return has_content;
                }
                has_content = true;
                lexer->mark_end(lexer);
                continue;
            }
        }

        // Render arguments: stop before top-level ',' or ')' separating arguments
        if (mode == RENDER_ARG && brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) {
            if (c == ',' || c == ')') {
                break;
            }
        }

        // Const tag expression: stop before optional top-level ';' terminating the tag
        if (mode == CONST_EXPR && brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) {
            if (c == ';') {
                break;
            }
        }

        // For each-block iterable: stop before keyword `as` at top level after whitespace
        if (mode == EACH_ITERABLE && has_content && preceded_by_ws &&
            brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 &&
            c == 'a') {
            advance(lexer);
            if (lexer->lookahead == 's') {
                advance(lexer);
                if (!is_ident_char(lexer->lookahead)) {
                    // Do not update mark_end: token ends right after the iterable expression.
                    return true;
                }
            }
            while (!lexer->eof(lexer) && is_ident_char(lexer->lookahead)) {
                advance(lexer);
            }
            has_content = true;
            preceded_by_ws = false;
            lexer->mark_end(lexer);
            continue;
        }

        // For await-block: stop before top-level `then` / `catch` keywords after whitespace.
        if (mode == AWAIT_EXPR && has_content && preceded_by_ws &&
            brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 &&
            (c == 't' || c == 'c')) {
            const char *kw = (c == 't') ? "then" : "catch";
            size_t kw_len = (c == 't') ? 4 : 5;
            size_t matched = 0;
            while (matched < kw_len && !lexer->eof(lexer) &&
                   lexer->lookahead == (int32_t)kw[matched]) {
                advance(lexer);
                matched++;
            }
            if (matched == kw_len && !is_ident_char(lexer->lookahead)) {
                // Do not update mark_end: token ends right after the future expression.
                return true;
            }
            while (!lexer->eof(lexer) && is_ident_char(lexer->lookahead)) {
                advance(lexer);
            }
            has_content = true;
            preceded_by_ws = false;
            lexer->mark_end(lexer);
            continue;
        }

        preceded_by_ws = false;

        if (is_ident_start(c)) {
            advance(lexer);
            while (!lexer->eof(lexer) && is_ident_char(lexer->lookahead)) {
                advance(lexer);
            }
            has_content = true;
            lexer->mark_end(lexer);
            continue;
        }

        if (c == '"') {
            scan_string_or_text_block(lexer);
            has_content = true;
            lexer->mark_end(lexer);
            continue;
        }

        if (c == '\'') {
            scan_char_literal(lexer);
            has_content = true;
            lexer->mark_end(lexer);
            continue;
        }

        if (c == '/') {
            advance(lexer);
            if (lexer->lookahead == '/') {
                advance(lexer);
                while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
                    advance(lexer);
                }
                has_content = true;
                lexer->mark_end(lexer);
                continue;
            } else if (lexer->lookahead == '*') {
                advance(lexer);
                while (!lexer->eof(lexer)) {
                    if (lexer->lookahead == '*') {
                        advance(lexer);
                        if (lexer->lookahead == '/') {
                            advance(lexer);
                            break;
                        }
                    } else {
                        advance(lexer);
                    }
                }
                has_content = true;
                lexer->mark_end(lexer);
                continue;
            } else {
                has_content = true;
                lexer->mark_end(lexer);
                continue;
            }
        }

        if (c == '{') {
            brace_depth++;
        } else if (c == '}') {
            brace_depth--;
        } else if (c == '(') {
            paren_depth++;
        } else if (c == ')') {
            if (paren_depth > 0) {
                paren_depth--;
            }
        } else if (c == '[') {
            bracket_depth++;
        } else if (c == ']') {
            if (bracket_depth > 0) {
                bracket_depth--;
            }
        }

        advance(lexer);
        has_content = true;
        lexer->mark_end(lexer);
    }

    return has_content;
}

void *tree_sitter_jui_external_scanner_create(void) {
    return NULL;
}

void tree_sitter_jui_external_scanner_destroy(void *payload) {
    (void)payload;
}

unsigned tree_sitter_jui_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload;
    (void)buffer;
    return 0;
}

void tree_sitter_jui_external_scanner_deserialize(
    void *payload,
    const char *buffer,
    unsigned length
) {
    (void)payload;
    (void)buffer;
    (void)length;
}

bool tree_sitter_jui_external_scanner_scan(
    void *payload,
    TSLexer *lexer,
    const bool *valid_symbols
) {
    (void)payload;

    if (valid_symbols[ERROR_SENTINEL]) {
        return false;
    }

    if (valid_symbols[SCRIPT_RAW_TEXT]) {
        return scan_raw_text(lexer, "script", 6, SCRIPT_RAW_TEXT);
    }

    if (valid_symbols[STYLE_RAW_TEXT]) {
        return scan_raw_text(lexer, "style", 5, STYLE_RAW_TEXT);
    }

    if (valid_symbols[EACH_ITERABLE]) {
        return scan_expression(lexer, EACH_ITERABLE);
    }

    if (valid_symbols[PAREN_EXPRESSION]) {
        return scan_expression(lexer, PAREN_EXPRESSION);
    }

    if (valid_symbols[RENDER_CALLEE]) {
        return scan_expression(lexer, RENDER_CALLEE);
    }

    if (valid_symbols[RENDER_ARG]) {
        return scan_expression(lexer, RENDER_ARG);
    }

    if (valid_symbols[CONST_EXPR]) {
        return scan_expression(lexer, CONST_EXPR);
    }

    if (valid_symbols[AWAIT_EXPR]) {
        return scan_expression(lexer, AWAIT_EXPR);
    }

    if (valid_symbols[RAW_EXPRESSION]) {
        return scan_expression(lexer, RAW_EXPRESSION);
    }

    if (valid_symbols[TEXT]) {
        return scan_text(lexer);
    }

    return false;
}
