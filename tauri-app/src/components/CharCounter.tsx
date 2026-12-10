import {
  DESCRIPTION_LIMIT,
  TAGS_LIMIT,
  TITLE_LIMIT,
  formatThousands,
  tagsCharacterCountFromRaw,
  utf16Length,
} from "../logic";

export type CharCounterKind = "plain" | "tags";

export interface CharCounterProps {
  /** Current field value. `kind="tags"` expects raw comma-separated input. */
  value: string;
  /** Maximum permitted count; `100` title, `5000` description, `500` tags. */
  max: number;
  kind?: CharCounterKind;
  /** Optional explicit id for aria wiring. */
  id?: string;
}

// Single source: the limits live in `logic.ts` (shared with the card
// validation and the Rust `YoutubeLimits` mirror); re-exported here so
// existing consumers keep one import site.
export const CHAR_COUNTER_TITLE_MAX = TITLE_LIMIT;
export const CHAR_COUNTER_DESCRIPTION_MAX = DESCRIPTION_LIMIT;
export const CHAR_COUNTER_TAGS_MAX = TAGS_LIMIT;

/**
 * Counter with over-limit reddening. `plain` counts UTF-16 units;
 * `tags` counts `tags_character_count` (quoted-space +2, separator
 * commas). Renders `current / max` in tabular numerals.
 */
export function CharCounter({ value, max, kind = "plain", id }: CharCounterProps) {
  const count = kind === "tags" ? tagsCharacterCountFromRaw(value) : utf16Length(value);
  const over = count > max;
  return (
    <span
      className={over ? "char-counter char-counter-over" : "char-counter"}
      id={id}
      data-over-limit={over ? "true" : "false"}
    >
      {formatThousands(count)} / {formatThousands(max)}
      {/* Over-limit state is colour-only visually; pair it with text
          for assistive technology (WCAG 1.4.1). Not a live region:
          counters update per keystroke. */}
      {over ? <span className="sr-only">, over limit</span> : null}
    </span>
  );
}
