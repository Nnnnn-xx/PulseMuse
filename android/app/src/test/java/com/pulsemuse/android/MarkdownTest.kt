package com.pulsemuse.android

import com.pulsemuse.android.ui.InlineSpan
import com.pulsemuse.android.ui.InlineStyle
import com.pulsemuse.android.ui.MarkdownBlock
import com.pulsemuse.android.ui.parseMarkdown
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkdownTest {
    private fun spansOf(blocks: List<MarkdownBlock>): List<InlineSpan> =
        blocks.flatMap { block ->
            when (block) {
                is MarkdownBlock.Paragraph -> block.lines.flatMap { it.spans }
                is MarkdownBlock.ListBlock -> block.items.flatMap { it.spans }
                is MarkdownBlock.CodeBlock -> emptyList()
            }
        }

    @Test
    fun rendersBoldItalicInlineCodeAndLists() {
        val blocks = parseMarkdown("**粗体** 和 *斜体* 与 `code`\n- 项目一\n- 项目二")
        val spans = spansOf(blocks)

        assertTrue(spans.any { it.text == "粗体" && InlineStyle.Bold in it.styles })
        assertTrue(spans.any { it.text == "斜体" && InlineStyle.Italic in it.styles })
        assertTrue(spans.any { it.text == "code" && InlineStyle.Code in it.styles })

        val list = blocks.filterIsInstance<MarkdownBlock.ListBlock>().single()
        assertFalse(list.ordered)
        assertEquals(2, list.items.size)
        assertEquals("项目一", list.items[0].spans.joinToString("") { it.text })
        assertEquals("项目二", list.items[1].spans.joinToString("") { it.text })
    }

    @Test
    fun stylesQuotesAndBracketActions() {
        val blocks = parseMarkdown("\"你好\"（微笑）[动作]【提示】")
        val spans = spansOf(blocks)

        assertTrue(spans.any { it.text == "你好" && InlineStyle.Dialogue in it.styles })
        assertTrue(spans.any { it.text == "微笑" && InlineStyle.Action in it.styles })
        assertTrue(spans.any { it.text == "动作" && InlineStyle.Action in it.styles })
        assertTrue(spans.any { it.text == "提示" && InlineStyle.Action in it.styles })
        assertTrue(spans.any { it.text == "（" && InlineStyle.Action in it.styles })
        assertTrue(spans.any { it.text == "）" && InlineStyle.Action in it.styles })
    }

    @Test
    fun parsesFencedCodeBlock() {
        val blocks = parseMarkdown("前\n```kotlin\nval x = 1\n```\n后")
        val code = blocks.filterIsInstance<MarkdownBlock.CodeBlock>().single()
        assertEquals("val x = 1", code.code)
        assertEquals(2, blocks.filterIsInstance<MarkdownBlock.Paragraph>().size)
    }

    @Test
    fun parsesAiMarkSpans() {
        val blocks = parseMarkdown("<span class=\"ai-mark ai-mark-censored\">秘密</span>")
        val spans = spansOf(blocks)
        assertTrue(spans.any { it.text == "秘密" && InlineStyle.Censored in it.styles })
    }

    @Test
    fun unclosedMarkersStayPlainText() {
        val blocks = parseMarkdown("**未闭合")
        val spans = spansOf(blocks)
        assertTrue(spans.any { it.text == "**未闭合" })
        assertFalse(spans.any { InlineStyle.Bold in it.styles })
    }

    @Test
    fun parsesOrderedListAndParagraphs() {
        val blocks = parseMarkdown("1. 第一\n2. 第二\n\n段落")
        val list = blocks.filterIsInstance<MarkdownBlock.ListBlock>().single()
        assertTrue(list.ordered)
        assertEquals(2, list.items.size)
        val paragraph = blocks.filterIsInstance<MarkdownBlock.Paragraph>().single()
        assertEquals("段落", paragraph.lines.single().spans.joinToString("") { it.text })
    }
}
