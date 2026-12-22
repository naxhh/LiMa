/**
 * Copies `text`. `navigator.clipboard` only exists on HTTPS and localhost, and LiMa is often
 * served over plain HTTP on the LAN, so this falls back to selecting `source` and running the
 * old copy command. Returns false when neither worked (the text is left selected for Ctrl+C).
 */
export async function copyText(text: string, source?: HTMLInputElement | null): Promise<boolean> {
  if (window.isSecureContext && navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Denied: fall through to the selection route.
    }
  }
  if (!source) return false;
  source.focus();
  source.select();
  try {
    return document.execCommand("copy");
  } catch {
    return false;
  }
}
