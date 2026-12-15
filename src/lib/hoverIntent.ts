// When a hover card opens and closes. It opens after resting on a row for a moment
// and stays a little after the pointer leaves, so the pointer can reach the card.
// The two waits are separate: the old card's closing never cancels the next one.

export const OPEN_AFTER = 450;
export const CLOSE_AFTER = 300;

type Timer = ReturnType<typeof setTimeout>;

export class HoverIntent {
  private opening: Timer | undefined;
  private closing: Timer | undefined;
  /** The row whose card is on screen. */
  private shown: string | null = null;

  constructor(private hide: () => void) {}

  /** The pointer is on a row. `show` puts its card up; false when it can't be shown now. */
  enter(key: string, show: () => boolean) {
    clearTimeout(this.opening);
    if (key === this.shown) {
      this.keep(); // back from the card to its own row
      return;
    }
    this.opening = setTimeout(() => {
      if (!show()) return;
      clearTimeout(this.closing);
      this.shown = key;
    }, OPEN_AFTER);
  }

  /** The pointer left a row or the card. */
  leave() {
    clearTimeout(this.opening);
    clearTimeout(this.closing);
    this.closing = setTimeout(() => this.close(), CLOSE_AFTER);
  }

  /** The pointer reached the card. */
  keep() {
    clearTimeout(this.closing);
  }

  /** Close now and open nothing: a click, a scroll, a menu. */
  end() {
    clearTimeout(this.opening);
    clearTimeout(this.closing);
    this.close();
  }

  private close() {
    this.shown = null;
    this.hide();
  }
}
