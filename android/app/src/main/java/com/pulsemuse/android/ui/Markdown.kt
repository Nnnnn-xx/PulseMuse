package com.pulsemuse.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp

enum class InlineStyle {
    Bold,
    Italic,
    Code,
    Link,
    Dialogue,
    Action,
    Emphasis,
    Censored,
    Strikethrough,
    Highlight,
    Underline,
    Handwritten,
    Messy,
}

data class InlineSpan(val text: String, val styles: Set<InlineStyle>)

data class InlineLine(val spans: List<InlineSpan>)

sealed interface MarkdownBlock {
    data class Paragraph(val lines: List<InlineLine>) : MarkdownBlock
    data class CodeBlock(val code: String) : MarkdownBlock
    data class ListBlock(val ordered: Boolean, val items: List<InlineLine>) : MarkdownBlock
}

private class InlineRule(
    val regex: Regex,
    val build: (MatchResult, Set<InlineStyle>) -> List<InlineSpan>,
)

private fun styled(text: String, styles: Set<InlineStyle>): List<InlineSpan> =
    if (text.isEmpty()) emptyList() else listOf(InlineSpan(text, styles))

private fun wrapped(
    prefix: String,
    inner: String,
    suffix: String,
    styles: Set<InlineStyle>,
): List<InlineSpan> =
    styled(prefix, styles) + parseInline(inner, styles) + styled(suffix, styles)

private fun markStyle(name: String): InlineStyle = when (name) {
    "emphasis" -> InlineStyle.Emphasis
    "censored" -> InlineStyle.Censored
    "strikethrough" -> InlineStyle.Strikethrough
    "highlight" -> InlineStyle.Highlight
    "underline" -> InlineStyle.Underline
    "handwritten" -> InlineStyle.Handwritten
    else -> InlineStyle.Messy
}

private val inlineRules = listOf(
    InlineRule(Regex("`([^`\\n]+)`")) { match, base ->
        styled(match.groupValues[1], base + InlineStyle.Code)
    },
    InlineRule(Regex("\\[([^\\]\\n]+)\\]\\((https?://[^\\s)]+)\\)")) { match, base ->
        styled(match.groupValues[1], base + InlineStyle.Link)
    },
    InlineRule(
        Regex(
            "<span class=\"ai-mark ai-mark-(emphasis|censored|strikethrough|highlight|underline|handwritten|messy)\">([^\\n]*?)</span>",
        ),
    ) { match, base ->
        parseInline(match.groupValues[2], base + markStyle(match.groupValues[1]))
    },
    InlineRule(Regex("\\*\\*([^\\n*]+)\\*\\*")) { match, base ->
        parseInline(match.groupValues[1], base + InlineStyle.Bold)
    },
    InlineRule(Regex("\\*([^*\\n]+)\\*")) { match, base ->
        parseInline(match.groupValues[1], base + InlineStyle.Italic)
    },
    InlineRule(Regex("(?<![A-Za-z0-9_])_([^_\\n]+)_(?![A-Za-z0-9_])")) { match, base ->
        parseInline(match.groupValues[1], base + InlineStyle.Italic)
    },
    InlineRule(Regex("~~([^~\\n]+)~~")) { match, base ->
        parseInline(match.groupValues[1], base + InlineStyle.Strikethrough)
    },
    InlineRule(Regex("\"([^\"\\n]*)\"")) { match, base ->
        wrapped("\"", match.groupValues[1], "\"", base + InlineStyle.Dialogue)
    },
    InlineRule(Regex("“([^”\\n]*)”")) { match, base ->
        wrapped("“", match.groupValues[1], "”", base + InlineStyle.Dialogue)
    },
    InlineRule(Regex("\\(([^)\\n]*)\\)")) { match, base ->
        wrapped("(", match.groupValues[1], ")", base + InlineStyle.Action)
    },
    InlineRule(Regex("（([^）\\n]*)）")) { match, base ->
        wrapped("（", match.groupValues[1], "）", base + InlineStyle.Action)
    },
    InlineRule(Regex("\\[([^\\]\\n]*)\\]")) { match, base ->
        wrapped("[", match.groupValues[1], "]", base + InlineStyle.Action)
    },
    InlineRule(Regex("【([^】\\n]*)】")) { match, base ->
        wrapped("【", match.groupValues[1], "】", base + InlineStyle.Action)
    },
    InlineRule(Regex("<([^>\\n]*)>")) { match, base ->
        wrapped("<", match.groupValues[1], ">", base + InlineStyle.Action)
    },
)

private fun earliestMatch(
    text: String,
    from: Int,
    base: Set<InlineStyle>,
): Pair<IntRange, List<InlineSpan>>? {
    var bestMatch: MatchResult? = null
    var bestRule: InlineRule? = null
    for (rule in inlineRules) {
        val match = rule.regex.find(text, from) ?: continue
        if (bestMatch == null || match.range.first < bestMatch.range.first) {
            bestMatch = match
            bestRule = rule
        }
    }
    val match = bestMatch ?: return null
    val rule = bestRule ?: return null
    return match.range to rule.build(match, base)
}

internal fun parseInline(text: String, base: Set<InlineStyle> = emptySet()): List<InlineSpan> {
    val spans = mutableListOf<InlineSpan>()
    var index = 0
    while (index < text.length) {
        val found = earliestMatch(text, index, base)
        if (found == null) {
            spans += InlineSpan(text.substring(index), base)
            break
        }
        val (range, matchSpans) = found
        if (range.first > index) {
            spans += InlineSpan(text.substring(index, range.first), base)
        }
        spans += matchSpans
        index = range.last + 1
    }
    return spans.filter { it.text.isNotEmpty() }
}

private val unorderedListRegex = Regex("^\\s*[-*+]\\s+(.*)$")
private val orderedListRegex = Regex("^\\s*\\d+[.)]\\s+(.*)$")

private fun parseTextBlocks(text: String): List<MarkdownBlock> {
    val blocks = mutableListOf<MarkdownBlock>()
    val paragraph = mutableListOf<InlineLine>()
    var listOrdered: Boolean? = null
    val listItems = mutableListOf<InlineLine>()

    fun flushParagraph() {
        if (paragraph.isNotEmpty()) {
            blocks += MarkdownBlock.Paragraph(paragraph.toList())
            paragraph.clear()
        }
    }

    fun flushList() {
        val ordered = listOrdered
        if (ordered != null && listItems.isNotEmpty()) {
            blocks += MarkdownBlock.ListBlock(ordered, listItems.toList())
            listItems.clear()
        }
        listOrdered = null
    }

    for (line in text.split('\n')) {
        val unordered = unorderedListRegex.find(line)
        val ordered = orderedListRegex.find(line)
        if (unordered != null || ordered != null) {
            flushParagraph()
            val isOrdered = ordered != null
            if (listOrdered != null && listOrdered != isOrdered) {
                flushList()
            }
            listOrdered = isOrdered
            val content = (unordered ?: ordered)!!.groupValues[1]
            listItems += InlineLine(parseInline(content))
        } else if (line.isBlank()) {
            flushParagraph()
            flushList()
        } else {
            flushList()
            paragraph += InlineLine(parseInline(line))
        }
    }
    flushParagraph()
    flushList()
    return blocks
}

/** 解析基础 Markdown、引号对白与括号动作；不执行任何原始 HTML。 */
fun parseMarkdown(source: String): List<MarkdownBlock> {
    val normalized = source.replace("\r\n", "\n").replace('\r', '\n')
    val blocks = mutableListOf<MarkdownBlock>()
    normalized.split("```").forEachIndexed { index, segment ->
        if (index % 2 == 1) {
            var code = segment
            val firstNewline = code.indexOf('\n')
            if (firstNewline >= 0) {
                code = code.substring(firstNewline + 1)
            }
            blocks += MarkdownBlock.CodeBlock(code.trimEnd('\n'))
        } else {
            blocks += parseTextBlocks(segment)
        }
    }
    return blocks
}

private fun AnnotatedString.Builder.appendInline(
    line: InlineLine,
    contentColor: Color,
    dialogueColor: Color,
    actionColor: Color,
    linkColor: Color,
    codeBackground: Color,
    highlightColor: Color,
) {
    line.spans.forEach { span ->
        val styles = span.styles
        val spanStyle = SpanStyle(
            fontWeight = if (InlineStyle.Bold in styles || InlineStyle.Emphasis in styles) {
                FontWeight.Bold
            } else {
                null
            },
            fontStyle = if (
                InlineStyle.Italic in styles ||
                InlineStyle.Handwritten in styles ||
                InlineStyle.Messy in styles
            ) {
                FontStyle.Italic
            } else {
                null
            },
            fontFamily = if (InlineStyle.Code in styles) FontFamily.Monospace else null,
            textDecoration = when {
                InlineStyle.Strikethrough in styles -> TextDecoration.LineThrough
                InlineStyle.Underline in styles -> TextDecoration.Underline
                else -> null
            },
            color = when {
                InlineStyle.Censored in styles -> contentColor
                InlineStyle.Dialogue in styles || InlineStyle.Emphasis in styles -> dialogueColor
                InlineStyle.Action in styles -> actionColor
                InlineStyle.Link in styles -> linkColor
                else -> Color.Unspecified
            },
            background = when {
                InlineStyle.Censored in styles -> contentColor
                InlineStyle.Code in styles -> codeBackground
                InlineStyle.Highlight in styles -> highlightColor
                else -> Color.Unspecified
            },
        )
        withStyle(spanStyle) { append(span.text) }
    }
}

@Composable
fun MarkdownContent(
    text: String,
    modifier: Modifier = Modifier,
    contentColor: Color = LocalContentColor.current,
    dialogueColor: Color = MaterialTheme.colorScheme.primary,
    actionColor: Color = MaterialTheme.colorScheme.tertiary,
    linkColor: Color = MaterialTheme.colorScheme.primary,
    codeBackground: Color = MaterialTheme.colorScheme.surfaceVariant,
    highlightColor: Color = Color(0x47DE7EA5),
) {
    val blocks = remember(text) { parseMarkdown(text) }
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        blocks.forEach { block ->
            when (block) {
                is MarkdownBlock.Paragraph -> {
                    val annotated = buildAnnotatedString {
                        block.lines.forEachIndexed { index, line ->
                            if (index > 0) append("\n")
                            appendInline(
                                line,
                                contentColor,
                                dialogueColor,
                                actionColor,
                                linkColor,
                                codeBackground,
                                highlightColor,
                            )
                        }
                    }
                    Text(annotated)
                }

                is MarkdownBlock.CodeBlock -> {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(codeBackground, RoundedCornerShape(6.dp))
                            .padding(8.dp),
                    ) {
                        Text(
                            block.code,
                            fontFamily = FontFamily.Monospace,
                            style = MaterialTheme.typography.bodySmall,
                            color = contentColor,
                        )
                    }
                }

                is MarkdownBlock.ListBlock -> {
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        block.items.forEachIndexed { index, item ->
                            Row {
                                Text(
                                    if (block.ordered) "${index + 1}. " else "• ",
                                    color = contentColor,
                                )
                                Text(
                                    buildAnnotatedString {
                                        appendInline(
                                            item,
                                            contentColor,
                                            dialogueColor,
                                            actionColor,
                                            linkColor,
                                            codeBackground,
                                            highlightColor,
                                        )
                                    },
                                    modifier = Modifier.weight(1f),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
