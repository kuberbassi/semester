package com.semester.app.ui.components

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Base64
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.FormatAlignLeft
import androidx.compose.material.icons.automirrored.rounded.FormatAlignRight
import androidx.compose.material.icons.automirrored.rounded.FormatListBulleted
import androidx.compose.material.icons.automirrored.rounded.Redo
import androidx.compose.material.icons.automirrored.rounded.Undo
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.FormatAlignCenter
import androidx.compose.material.icons.rounded.FormatBold
import androidx.compose.material.icons.rounded.FormatItalic
import androidx.compose.material.icons.rounded.FormatListNumbered
import androidx.compose.material.icons.rounded.FormatQuote
import androidx.compose.material.icons.rounded.FormatStrikethrough
import androidx.compose.material.icons.rounded.FormatUnderlined
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.LooksOne
import androidx.compose.material.icons.rounded.LooksTwo
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.Locale

/** Local-only rich note editor that shares the desktop app's HTML note format. */
@Composable
fun RichNoteEditor(
    content: String,
    editable: Boolean,
    textColor: Color,
    onContentChange: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val editor = remember { mutableStateOf<RichNoteWebView?>(null) }
    var showLinkDialog by remember { mutableStateOf(false) }
    var linkUrl by remember { mutableStateOf("") }
    var previewMode by remember { mutableStateOf(false) }
    val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) runCatching {
            val mime = context.contentResolver.getType(uri).orEmpty().lowercase(Locale.ROOT)
            require(mime in setOf("image/png", "image/jpeg", "image/gif", "image/webp"))
            val output = ByteArrayOutputStream()
            context.contentResolver.openInputStream(uri)?.use { input ->
                val buffer = ByteArray(16 * 1024)
                var total = 0
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    total += read
                    require(total <= 3 * 1024 * 1024) { "Image is larger than 3 MB" }
                    output.write(buffer, 0, read)
                }
            } ?: error("Could not open image")
            val encoded = Base64.encodeToString(output.toByteArray(), Base64.NO_WRAP)
            editor.value?.runCommand("image", "data:$mime;base64,$encoded")
        }
    }

    if (showLinkDialog) {
        AlertDialog(
            onDismissRequest = { showLinkDialog = false },
            title = { Text("Add link") },
            text = {
                OutlinedTextField(
                    value = linkUrl,
                    onValueChange = { linkUrl = it },
                    label = { Text("https://…") },
                    singleLine = true,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    val raw = linkUrl.trim()
                    val normalized = if (raw.contains("://") || raw.startsWith("mailto:") || raw.startsWith("tel:")) raw else "https://$raw"
                    if (raw.isNotBlank() && Uri.parse(normalized).scheme in setOf("https", "http", "mailto", "tel")) {
                        editor.value?.runCommand("link", normalized)
                    }
                    linkUrl = ""
                    showLinkDialog = false
                }) { Text("Insert") }
            },
            dismissButton = { TextButton(onClick = { showLinkDialog = false }) { Text("Cancel") } },
        )
    }

    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AndroidView(
            modifier = Modifier.fillMaxWidth().height(250.dp).clip(RoundedCornerShape(16.dp)),
            factory = { viewContext ->
                RichNoteWebView(viewContext).also { view ->
                    editor.value = view
                    view.documentChange = onContentChange
                    view.updateDocument(content, editable, previewMode, textColor.toCssHex())
                }
            },
            update = { view ->
                editor.value = view
                view.documentChange = onContentChange
                view.updateDocument(content, editable, previewMode, textColor.toCssHex())
            },
            onRelease = { view ->
                view.documentChange = null
                view.stopLoading()
                view.removeJavascriptInterface("SemesterNotes")
                view.destroy()
                if (editor.value === view) editor.value = null
            },
        )

        if (editable) {
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                IconButton(onClick = { previewMode = !previewMode }) {
                    Icon(
                        imageVector = if (previewMode) Icons.Rounded.Edit else Icons.Rounded.Visibility,
                        contentDescription = if (previewMode) "Edit note" else "Preview note",
                        tint = MaterialTheme.colorScheme.primary,
                    )
                }
                if (!previewMode) {
                    val actions = listOf(
                        Icons.Rounded.FormatBold to ("Bold" to "bold"),
                        Icons.Rounded.FormatItalic to ("Italic" to "italic"),
                        Icons.Rounded.FormatUnderlined to ("Underline" to "underline"),
                        Icons.Rounded.FormatStrikethrough to ("Strikethrough" to "strikeThrough"),
                        Icons.Rounded.LooksOne to ("Heading 1" to "H1"),
                        Icons.Rounded.LooksTwo to ("Heading 2" to "H2"),
                        Icons.Rounded.FormatQuote to ("Quote" to "BLOCKQUOTE"),
                        Icons.AutoMirrored.Rounded.FormatListBulleted to ("Bulleted list" to "insertUnorderedList"),
                        Icons.Rounded.FormatListNumbered to ("Numbered list" to "insertOrderedList"),
                        Icons.AutoMirrored.Rounded.FormatAlignLeft to ("Align left" to "justifyLeft"),
                        Icons.Rounded.FormatAlignCenter to ("Align center" to "justifyCenter"),
                        Icons.AutoMirrored.Rounded.FormatAlignRight to ("Align right" to "justifyRight"),
                        Icons.Rounded.Code to ("Code block" to "PRE"),
                        Icons.Rounded.Link to ("Insert link" to "LINK"),
                        Icons.Rounded.Image to ("Insert image" to "IMAGE"),
                        Icons.AutoMirrored.Rounded.Undo to ("Undo" to "undo"),
                        Icons.AutoMirrored.Rounded.Redo to ("Redo" to "redo"),
                    )
                    actions.forEach { (icon, action) ->
                        IconButton(onClick = {
                            when (action.second) {
                                "LINK" -> showLinkDialog = true
                                "IMAGE" -> imagePicker.launch("image/*")
                                else -> editor.value?.runCommand(action.second)
                            }
                        }) {
                            Icon(
                                imageVector = icon,
                                contentDescription = action.first,
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
    }
}

private class RichNoteWebView(context: Context) : WebView(context) {
    var documentChange: ((String) -> Unit)? = null
    private var ready = false
    private var lastEmittedHtml: String? = null
    private var pendingHtml = ""
    private var pendingEditable = true
    private var pendingPreview = false
    private var pendingTextColor = "#E8EAF5"

    init {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = false
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.javaScriptCanOpenWindowsAutomatically = false
        settings.setSupportMultipleWindows(false)
        settings.blockNetworkLoads = true
        settings.mixedContentMode = android.webkit.WebSettings.MIXED_CONTENT_NEVER_ALLOW
        isVerticalScrollBarEnabled = true
        isHorizontalScrollBarEnabled = false
        setBackgroundColor(android.graphics.Color.TRANSPARENT)
        addJavascriptInterface(NoteBridge(this), "SemesterNotes")
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean = true

            @Suppress("DEPRECATION")
            override fun shouldOverrideUrlLoading(view: WebView?, url: String?): Boolean = true

            override fun onPageFinished(view: WebView?, url: String?) {
                ready = true
                syncDocument()
            }
        }
        loadDataWithBaseURL("https://semester.local/", EDITOR_DOCUMENT, "text/html", "UTF-8", null)
    }

    fun updateDocument(html: String, editable: Boolean, preview: Boolean, textColor: String) {
        // Preserve the WebView's live HTML after input. Normalizing plain text into
        // paragraph tags on each Compose update can reset the insertion caret.
        pendingHtml = if (html == lastEmittedHtml) html else normalizeNoteHtml(html)
        pendingEditable = editable
        pendingPreview = preview
        pendingTextColor = textColor
        syncDocument()
    }

    fun runCommand(command: String) {
        runCommand(command, "")
    }

    fun runCommand(command: String, value: String) {
        if (!ready || !pendingEditable || pendingPreview) return
        evaluateJavascript("window.noteCommand(${JSONObject.quote(command)}, ${JSONObject.quote(value)});", null)
    }

    private fun syncDocument() {
        if (!ready) return
        evaluateJavascript(
            "window.setNoteDocument(${JSONObject.quote(pendingHtml)}, $pendingEditable, $pendingPreview, ${JSONObject.quote(pendingTextColor)});",
            null,
        )
    }

    private fun publishDocumentChange(html: String) {
        lastEmittedHtml = html
        documentChange?.invoke(html)
    }

    private class NoteBridge(private val view: RichNoteWebView) {
        @JavascriptInterface
        fun onChange(html: String) {
            view.post { view.publishDocumentChange(html) }
        }

        @JavascriptInterface
        fun openLink(url: String) {
            view.post {
                runCatching {
                    val uri = Uri.parse(url)
                    if (uri.scheme in setOf("https", "http", "mailto", "tel")) {
                        view.context.startActivity(Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                    }
                }
            }
        }
    }

    companion object {
        private const val EDITOR_DOCUMENT = """
            <!doctype html><html><head><meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1">
            <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'none'; frame-src 'none';">
            <style>
              * { box-sizing: border-box; }
              html, body { margin: 0; min-height: 100%; background: transparent; color: #e8eaf5; font: 16px sans-serif; }
              body { padding: 14px; }
              #note, #preview { min-height: 210px; outline: none; line-height: 1.55; overflow-wrap: anywhere; }
              #preview { display: none; }
              #note:empty:before { content: 'Start writing…'; color: #81899e; }
              h1 { font-size: 1.55em; } h2 { font-size: 1.3em; }
              blockquote { border-left: 3px solid #818cf8; margin-left: 0; padding-left: 12px; color: #aab3c7; }
              pre, code { font-family: monospace; background: #ffffff12; border-radius: 5px; }
              pre { padding: 10px; white-space: pre-wrap; }
              img { max-width: 100%; height: auto; }
              table { border-collapse: collapse; width: 100%; } td, th { border: 1px solid #ffffff30; padding: 5px 7px; }
              a { color: #9aa8ff; text-decoration: underline; }
              ul, ol { padding-left: 24px; }
            </style></head><body><div id="note" contenteditable="true" role="textbox" aria-multiline="true"></div><div id="preview" aria-live="polite"></div>
            <script>
              (function () {
                var editor = document.getElementById('note');
                var preview = document.getElementById('preview');
                var allowed = new Set(['P','DIV','BR','H1','H2','H3','H4','H5','H6','STRONG','B','EM','I','U','S','DEL','UL','OL','LI','BLOCKQUOTE','PRE','CODE','A','IMG','TABLE','THEAD','TBODY','TR','TH','TD','INPUT','LABEL','HR']);
                var forbidden = new Set(['SCRIPT','STYLE','IFRAME','OBJECT','EMBED','SVG','MATH','FORM','VIDEO','AUDIO']);
                function safeUrl(value) {
                  try { var parsed = new URL(value, 'https://semester.local/'); return ['https:','http:','mailto:','tel:'].indexOf(parsed.protocol) >= 0; }
                  catch (_) { return false; }
                }
                function sanitize(root) {
                  Array.from(root.children).forEach(function (node) {
                    if (node.tagName === 'IFRAME') {
                      var videoUrl = node.getAttribute('src');
                      node.replaceWith(document.createTextNode(videoUrl && safeUrl(videoUrl) ? videoUrl : ''));
                      return;
                    }
                    if (forbidden.has(node.tagName)) { node.remove(); return; }
                    sanitize(node);
                    if (!allowed.has(node.tagName)) {
                      var children = Array.from(node.childNodes);
                      if (children.length) node.replaceWith.apply(node, children); else node.remove();
                      return;
                    }
                    var textAlign = node.style && ['left','center','right','justify'].indexOf(node.style.textAlign) >= 0 ? node.style.textAlign : '';
                    var href = node.tagName === 'A' ? node.getAttribute('href') : null;
                    var src = node.tagName === 'IMG' ? node.getAttribute('src') : null;
                    var inputType = node.tagName === 'INPUT' ? node.getAttribute('type') : null;
                    var checked = node.tagName === 'INPUT' && node.checked;
                    var dataType = node.getAttribute('data-type');
                    var dataChecked = node.getAttribute('data-checked');
                    Array.from(node.attributes).forEach(function (attr) { node.removeAttribute(attr.name); });
                    if (textAlign) node.setAttribute('style', 'text-align:' + textAlign);
                    if ((node.tagName === 'UL' && dataType === 'taskList') || (node.tagName === 'LI' && dataType === 'taskItem')) node.setAttribute('data-type', dataType);
                    if (node.tagName === 'LI' && (dataChecked === 'true' || dataChecked === 'false')) node.setAttribute('data-checked', dataChecked);
                    if (node.tagName === 'A') {
                      if (href && safeUrl(href)) node.setAttribute('href', href);
                    }
                    if (node.tagName === 'IMG') {
                      if (!src || (!/^data:image\/(png|jpeg|gif|webp);base64,/i.test(src) && !safeUrl(src))) { node.remove(); return; }
                      node.setAttribute('src', src);
                    }
                    if (node.tagName === 'INPUT') {
                      if (inputType !== 'checkbox') { node.remove(); return; }
                      node.setAttribute('type', 'checkbox'); node.setAttribute('disabled', 'disabled');
                      if (checked) node.setAttribute('checked', 'checked');
                    }
                  });
                }
                function emit() {
                  sanitize(editor);
                  SemesterNotes.onChange(editor.innerHTML);
                }
                function escapeHtml(value) {
                  return value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\"/g, '&quot;').replace(/'/g, '&#39;');
                }
                function inline(value) {
                  var html = escapeHtml(value);
                  // Remote images stay links: the editor is deliberately offline and
                  // must not silently fetch third-party content into a note.
                  html = html.replace(/!\[([^\]]*)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2">$1</a>');
                  html = html.replace(/`([^`]+)`/g, '<code>$1</code>');
                  html = html.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
                  html = html.replace(/__(.+?)__/g, '<strong>$1</strong>');
                  html = html.replace(/~~(.+?)~~/g, '<s>$1</s>');
                  html = html.replace(/\*([^*]+)\*/g, '<em>$1</em>');
                  html = html.replace(/(^|[^\w])_([^_]+)_/g, '$1<em>$2</em>');
                  html = html.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+|mailto:[^\s)]+|tel:[^\s)]+)\)/g, '<a href="$2">$1</a>');
                  html = html.replace(/(^|\s)(https?:\/\/[^\s<]+)/g, '$1<a href="$2">$2</a>');
                  return html;
                }
                function markdown(source) {
                  var lines = source.replace(/\r/g, '').split('\n');
                  var html = '', list = '', listKind = '', inCode = false, code = [];
                  function closeList() { if (list) { html += '</' + list + '>'; list = ''; listKind = ''; } }
                  lines.forEach(function (line) {
                    if (/^\s*```/.test(line)) { closeList(); if (inCode) { html += '<pre><code>' + escapeHtml(code.join('\n')) + '</code></pre>'; code = []; } inCode = !inCode; return; }
                    if (inCode) { code.push(line); return; }
                    var heading = line.match(/^\s{0,3}(#{1,6})\s+(.+)$/);
                    var ordered = line.match(/^\s*\d+[.)]\s+(.+)$/);
                    var task = line.match(/^\s*[-*+]\s+\[([ xX])\]\s+(.+)$/);
                    var bullet = line.match(/^\s*[-*+]\s+(.+)$/);
                    if (!line.trim()) { closeList(); return; }
                    if (heading) { closeList(); var level = heading[1].length; html += '<h' + level + '>' + inline(heading[2]) + '</h' + level + '>'; return; }
                    if (/^\s*>/.test(line)) { closeList(); html += '<blockquote><p>' + inline(line.replace(/^\s*>\s?/, '')) + '</p></blockquote>'; return; }
                    if (/^\s*(---+|___+|\*\*\*+)\s*$/.test(line)) { closeList(); html += '<hr>'; return; }
                    var kind = ordered ? 'ol' : task ? 'taskList' : bullet ? 'ul' : '';
                    if (kind) {
                      if (list && listKind !== kind) closeList();
                      if (!list) {
                        list = kind === 'taskList' ? 'ul' : kind;
                        listKind = kind;
                        html += kind === 'taskList' ? '<ul data-type="taskList">' : '<' + kind + '>';
                      }
                      if (task) {
                        var checked = task[1].toLowerCase() === 'x';
                        html += '<li data-type="taskItem" data-checked="' + checked + '"><label><input type="checkbox"' + (checked ? ' checked="checked"' : '') + '></label><div>' + inline(task[2]) + '</div></li>';
                      } else {
                        html += '<li>' + inline((ordered || bullet)[1]) + '</li>';
                      }
                      return;
                    }
                    closeList(); html += '<p>' + inline(line) + '</p>';
                  });
                  closeList();
                  if (inCode) html += '<pre><code>' + escapeHtml(code.join('\n')) + '</code></pre>';
                  return html;
                }
                editor.addEventListener('input', emit);
                editor.addEventListener('paste', function (event) {
                  var text = event.clipboardData && event.clipboardData.getData('text/plain');
                  if (!text || !/(^\s{0,3}#{1,6}\s|^\s*>|^\s*[-*+]\s|^\s*\d+[.)]\s|```|\*\*|~~)/m.test(text)) return;
                  event.preventDefault();
                  document.execCommand('insertHTML', false, markdown(text));
                  emit();
                });
                editor.addEventListener('click', function (event) {
                  var link = event.target.closest('a');
                  if (link) { event.preventDefault(); if (link.href && safeUrl(link.href)) SemesterNotes.openLink(link.href); }
                });
                preview.addEventListener('click', function (event) {
                  var link = event.target.closest('a');
                  if (link) { event.preventDefault(); if (link.href && safeUrl(link.href)) SemesterNotes.openLink(link.href); }
                });
                window.setNoteDocument = function (html, editable, showPreview, color) {
                  var wrapper = document.createElement('div'); wrapper.innerHTML = html; sanitize(wrapper);
                  if (editor.innerHTML !== wrapper.innerHTML) editor.innerHTML = wrapper.innerHTML;
                  if (showPreview) {
                    var markdownText = editor.innerText || editor.textContent || '';
                    var markdownOnly = !/<(h[1-6]|strong|b|em|i|u|s|del|ul|ol|li|blockquote|pre|code|a|img|table)\b/i.test(editor.innerHTML);
                    var looksLikeMarkdown = /(^|\n)\s*(#{1,6}\s|>|[-*+]\s|\d+[.)]\s|```)|\*\*|~~|`/.test(markdownText);
                    if (markdownOnly && looksLikeMarkdown) preview.innerHTML = markdown(markdownText);
                    else preview.innerHTML = editor.innerHTML;
                    sanitize(preview);
                  }
                  editor.style.display = showPreview ? 'none' : 'block';
                  preview.style.display = showPreview ? 'block' : 'none';
                  editor.contentEditable = editable && !showPreview ? 'true' : 'false';
                  document.body.style.color = color;
                  editor.setAttribute('aria-readonly', editable && !showPreview ? 'false' : 'true');
                };
                window.noteCommand = function (command, value) {
                  editor.focus();
                  if (command === 'link') document.execCommand('createLink', false, value);
                  else if (command === 'image') document.execCommand('insertHTML', false, '<img src="' + value.replace(/&/g, '&amp;').replace(/"/g, '&quot;') + '">');
                  else if (command === 'H1' || command === 'H2' || command === 'BLOCKQUOTE' || command === 'PRE') document.execCommand('formatBlock', false, command.toLowerCase());
                  else document.execCommand(command, false, null);
                  emit();
                };
              })();
            </script></body></html>
        """
    }
}

private fun Color.toCssHex(): String = String.format(Locale.ROOT, "#%06X", toArgb() and 0xFFFFFF)

private fun normalizeNoteHtml(value: String): String {
    if (value.isBlank()) return ""
    val richTag = Regex("(?is)<(?:p|div|br|h[1-6]|ul|ol|li|strong|b|em|i|u|s|del|blockquote|pre|code|a|img|table)\\b")
    if (richTag.containsMatchIn(value)) return value
    return value.split('\n').joinToString("") { line ->
        "<p>${line.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")}</p>"
    }
}
