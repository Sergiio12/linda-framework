/** Quote every cell, use Spanish spreadsheet separators and neutralize formula strings. */
export function toCsv(
  headers: string[],
  rows: (string | number | null)[][],
): string {
  const cell = (value: string | number | null) => {
    let text = String(value ?? "");
    if (typeof value === "string" && /^\s*[=+\-@]/.test(text))
      text = "'" + text;
    return '"' + text.replaceAll('"', '""') + '"';
  };
  return (
    "\uFEFF" +
    [headers, ...rows].map((row) => row.map(cell).join(";")).join("\r\n") +
    "\r\n"
  );
}
export function downloadCsv(
  filename: string,
  headers: string[],
  rows: (string | number | null)[][],
) {
  const url = URL.createObjectURL(
    new Blob([toCsv(headers, rows)], { type: "text/csv;charset=utf-8" }),
  );
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30000);
}
