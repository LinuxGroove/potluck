"""Markdown and Luau to HTML, for the website (tools/website.py).

Only what the repository's own documents use: headings, paragraphs, lists
(nested by two spaces), tables, fenced code, quotes, inline code, bold,
italics and links. Headings get ids, so pages can link to them.
"""

import html
import re

KEYWORDS = {
    "and", "break", "continue", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while", "type", "export",
}
BUILTINS = {"require", "print", "pairs", "ipairs", "math", "string", "table", "vector", "tostring", "tonumber", "pcall", "error", "self", "typeof", "type"}


def slug(text):
    text = re.sub(r"<[^>]+>", "", text)
    text = html.unescape(text).lower()
    text = re.sub(r"[`*_]", "", text)
    return re.sub(r"[^a-z0-9]+", "-", text).strip("-") or "section"


def inline(text, link=None):
    """One line of markdown to HTML. `link(url)` can rewrite link targets."""
    out = []
    # split out code spans first, so nothing inside them is touched
    for i, part in enumerate(re.split(r"(`[^`]+`)", text)):
        if i % 2:
            out.append("<code>" + html.escape(part[1:-1]) + "</code>")
            continue
        s = html.escape(part, quote=False)
        s = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", s)
        s = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", s)
        s = re.sub(r"(?<![\w])_(?!\s)(.+?)(?<!\s)_(?![\w])", r"<em>\1</em>", s)

        def pic(m):
            src = html.unescape(m.group(2))
            if link:
                src = link(src)
            return f'<img src="{html.escape(src)}" alt="{m.group(1)}" loading="lazy">'

        s = re.sub(r"!\[([^\]]*)\]\(([^)\s]+)\)", pic, s)

        def a(m):
            href = html.unescape(m.group(2))
            if link:
                href = link(href)
            ext = ' rel="noopener"' if href.startswith("http") else ""
            return f'<a href="{html.escape(href)}"{ext}>{m.group(1)}</a>'

        s = re.sub(r"(?<!!)\[([^\]]+)\]\(([^)\s]+)\)", a, s)
        out.append(s)
    joined = "".join(out)
    # links whose text is code: [`x`](url)
    return re.sub(r"\[(<code>.*?</code>)\]\(([^)\s]+)\)", lambda m: f'<a href="{html.escape(link(m.group(2)) if link else m.group(2))}">{m.group(1)}</a>', joined)


def luau(code):
    """Luau source to HTML spans: comments, strings, numbers, keywords."""
    out = []
    pos = 0
    pattern = re.compile(
        r"(?P<comment>--\[(?P<eq>=*)\[.*?\](?P=eq)\]|--[^\n]*)"
        r"|(?P<string>\[(?P<eq2>=*)\[.*?\](?P=eq2)\]|\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)"
        r"|(?P<number>\b0x[0-9a-fA-F_]+\b|\b\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?\b)"
        r"|(?P<word>[A-Za-z_][A-Za-z0-9_]*)",
        re.S,
    )
    for m in pattern.finditer(code):
        out.append(html.escape(code[pos:m.start()]))
        text = html.escape(m.group(0))
        if m.group("comment"):
            out.append(f'<span class="c">{text}</span>')
        elif m.group("string"):
            out.append(f'<span class="s">{text}</span>')
        elif m.group("number"):
            out.append(f'<span class="n">{text}</span>')
        else:
            w = m.group("word")
            if w in KEYWORDS:
                out.append(f'<span class="k">{text}</span>')
            elif w in BUILTINS:
                out.append(f'<span class="b">{text}</span>')
            else:
                out.append(text)
        pos = m.end()
    out.append(html.escape(code[pos:]))
    return "".join(out)


def toml(code):
    """potluck.toml to HTML spans: comments, tables, keys and strings."""
    lines = []
    for line in code.split("\n"):
        m = re.match(r"^(\s*)(\[[^\]]*\])(.*)$", line)
        if m:
            lines.append(html.escape(m.group(1)) + f'<span class="k">{html.escape(m.group(2))}</span>' + _toml_rest(m.group(3)))
            continue
        m = re.match(r"^(\s*)([A-Za-z0-9_.\"-]+)(\s*=\s*)(.*)$", line)
        if m:
            lines.append(html.escape(m.group(1)) + f'<span class="b">{html.escape(m.group(2))}</span>' + html.escape(m.group(3)) + _toml_rest(m.group(4)))
            continue
        lines.append(_toml_rest(line))
    return "\n".join(lines)


def _toml_rest(s):
    out = []
    pos = 0
    for m in re.finditer(r"(?P<string>\"(?:\\.|[^\"\\])*\"|'[^']*')|(?P<comment>#.*$)|(?P<number>\b\d+(?:\.\d+)?\b|\btrue\b|\bfalse\b)", s):
        out.append(html.escape(s[pos:m.start()]))
        kind = "s" if m.group("string") else "c" if m.group("comment") else "n"
        out.append(f'<span class="{kind}">{html.escape(m.group(0))}</span>')
        pos = m.end()
    out.append(html.escape(s[pos:]))
    return "".join(out)


def code_block(code, lang=""):
    lang = (lang or "").strip().lower()
    if lang in ("luau", "lua"):
        body = luau(code)
    elif lang == "toml":
        body = toml(code)
    else:
        body = html.escape(code)
    label = f' data-lang="{html.escape(lang)}"' if lang else ""
    return f'<pre class="code"{label}><code>{body}</code></pre>'


def markdown(text, link=None, shift=0, toc=None):
    """Markdown to HTML. `shift` pushes headings down (1: # becomes h2);
    `toc` collects (level, id, html) for each heading."""
    lines = text.replace("\r\n", "\n").split("\n")
    out = []
    i = 0
    used = set()

    def heading_id(t):
        base = slug(t)
        hid, n = base, 2
        while hid in used:
            hid, n = f"{base}-{n}", n + 1
        used.add(hid)
        return hid

    def para(buf):
        if buf:
            out.append("<p>" + inline(" ".join(s.strip() for s in buf), link) + "</p>")

    buf = []
    while i < len(lines):
        line = lines[i]
        fence = re.match(r"^(\s*)```\s*(\S*)", line)
        if fence:
            para(buf)
            buf = []
            indent = len(fence.group(1))
            code = []
            i += 1
            while i < len(lines) and not re.match(r"^\s*```\s*$", lines[i]):
                code.append(lines[i][indent:] if lines[i][:indent].strip() == "" else lines[i])
                i += 1
            title = re.search(r"title=(\S+)", line)
            if title:
                out.append(f'<p class="file">Save as <code>{html.escape(title.group(1))}</code></p>')
            out.append(code_block("\n".join(code), fence.group(2)))
            i += 1
            continue
        h = re.match(r"^(#{1,6})\s+(.*)$", line)
        if h:
            para(buf)
            buf = []
            level = min(6, len(h.group(1)) + shift)
            content = inline(h.group(2).strip(), link)
            hid = heading_id(h.group(2))
            if toc is not None:
                toc.append((level, hid, content))
            out.append(f'<h{level} id="{hid}">{content}</h{level}>')
            i += 1
            continue
        if line.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|\s*$", lines[i + 1]):
            para(buf)
            buf = []
            cells = lambda l: [c.strip() for c in l.strip().strip("|").split("|")]
            head = cells(line)
            i += 2
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(cells(lines[i]))
                i += 1
            t = ['<div class="table"><table><thead><tr>']
            t += [f"<th>{inline(c, link)}</th>" for c in head]
            t.append("</tr></thead><tbody>")
            for r in rows:
                t.append("<tr>" + "".join(f"<td>{inline(c, link)}</td>" for c in r) + "</tr>")
            t.append("</tbody></table></div>")
            out.append("".join(t))
            continue
        if re.match(r"^\s*([-*]|\d+\.)\s+", line):
            para(buf)
            buf = []
            items, i = _list(lines, i, link)
            out.append(items)
            continue
        if line.startswith(">"):
            para(buf)
            buf = []
            quote = []
            while i < len(lines) and lines[i].startswith(">"):
                quote.append(lines[i][1:].strip())
                i += 1
            out.append("<blockquote>" + markdown("\n".join(quote), link) + "</blockquote>")
            continue
        if not line.strip():
            para(buf)
            buf = []
            i += 1
            continue
        buf.append(line)
        i += 1
    para(buf)
    return "\n".join(out)


def _list(lines, i, link):
    """A list starting at line i (and the lists nested in it)."""
    first = re.match(r"^(\s*)([-*]|\d+\.)\s+", lines[i])
    indent = len(first.group(1))
    tag = "ol" if first.group(2)[0].isdigit() else "ul"
    out = [f"<{tag}>"]
    while i < len(lines):
        m = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", lines[i])
        if not m or len(m.group(1)) != indent:
            if m and len(m.group(1)) > indent:
                nested, i = _list(lines, i, link)
                out[-1] = out[-1][: -len("</li>")] + nested + "</li>"
                continue
            break
        text = [m.group(3)]
        i += 1
        # lines that carry on the item
        while i < len(lines) and lines[i].strip() and not re.match(r"^\s*([-*]|\d+\.)\s+", lines[i]) and not lines[i].lstrip().startswith("```") and lines[i].startswith(" " * (indent + 1)):
            text.append(lines[i].strip())
            i += 1
        body = inline(" ".join(text), link)
        # a code block inside the item
        if i < len(lines) and lines[i].lstrip().startswith("```") and len(lines[i]) - len(lines[i].lstrip()) > indent:
            fence = re.match(r"^(\s*)```\s*(\S*)", lines[i])
            ind = len(fence.group(1))
            code = []
            i += 1
            while i < len(lines) and not re.match(r"^\s*```\s*$", lines[i]):
                code.append(lines[i][ind:])
                i += 1
            i += 1
            body += code_block("\n".join(code), fence.group(2))
        out.append(f"<li>{body}</li>")
        if i < len(lines) and not lines[i].strip():
            # a blank line ends the list unless another item follows
            j = i + 1
            if j < len(lines) and re.match(r"^\s*([-*]|\d+\.)\s+", lines[j]) and len(re.match(r"^(\s*)", lines[j]).group(1)) >= indent:
                i = j
                continue
            break
    out.append(f"</{tag}>")
    return "".join(out), i
