/** Display text preparation for model reasoning blocks. */

export function reasoningText(text: string): string {
  if (text[0] !== "<") return text;
  const opening = "<signature>";
  if (opening.startsWith(text)) return "";
  if (!text.startsWith(opening)) return text;
  const closing = "</signature>";
  const end = text.indexOf(closing, opening.length);
  if (end === -1) return "";
  let start = end + closing.length;
  while (start < text.length) {
    if (text[start] === "\n") start += 1;
    else if (text[start] === "\r" && text[start + 1] === "\n") start += 2;
    else break;
  }
  return text.slice(start);
}

export function firstReasoningLine(text: string): string {
  const newline = text.indexOf("\n");
  return newline === -1 ? text : text.slice(0, newline);
}

export function latestCompletedReasoningParagraphFirstLine(text: string): string {
  let summary = "";
  let paragraphStart = 0;
  const separator = /\r?\n(?:[\t ]*\r?\n)+/g;
  while (true) {
    const nextParagraph = separator.exec(text);
    const paragraphEnd = nextParagraph === null
      ? text.length
      : nextParagraph.index + nextParagraph[0].indexOf("\n");
    const newline = text.indexOf("\n", paragraphStart);
    if (newline !== -1 && newline <= paragraphEnd) {
      const candidate = text.slice(paragraphStart, newline).trim();
      if (candidate !== "") summary = candidate;
    }
    if (nextParagraph === null) return summary;
    paragraphStart = nextParagraph.index + nextParagraph[0].length;
  }
}

export function reasoningPreview(text: string, running: boolean): string {
  const display = reasoningText(text);
  if (!display.trim()) return "";
  const line = running
    ? latestCompletedReasoningParagraphFirstLine(display)
    : firstReasoningLine(display);
  return line.replaceAll("**", "");
}
