import { useCallback, useEffect, useRef, useState } from "react";

import { shouldAdoptServerValue } from "../logic";

/**
 * Debounced text-field draft (shared by the Task 8 screens; same
 * semantics as the upload card's local hook): keeps a local draft
 * while typing, commits after `delay` ms (default 500, C# WPF
 * `Delay=500` parity) or immediately on `flush()` (blur/Enter).
 * Server values are adopted when the draft is untouched, already
 * equal, or equal to the value last committed (the server may
 * normalize it). A draft that diverged mid-typing is never
 * overwritten. `locked` (e.g. a disabled fieldset) drops the pending
 * commit and reverts to the last server value.
 */
export function useDebouncedField(
  serverValue: string,
  commit: (value: string) => void,
  options: { delay?: number; locked?: boolean } = {},
): [string, (value: string) => void, () => void, () => void] {
  const { delay = 500, locked = false } = options;
  const [draft, setDraft] = useState(serverValue);
  const draftRef = useRef(serverValue);
  const lastServerRef = useRef(serverValue);
  const lastCommittedRef = useRef<string | null>(null);
  const timerRef = useRef<number | null>(null);
  const commitRef = useRef(commit);
  commitRef.current = commit;

  const cancel = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    lastCommittedRef.current = null;
    draftRef.current = lastServerRef.current;
    setDraft(lastServerRef.current);
  }, []);

  const flush = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (draftRef.current !== lastServerRef.current && draftRef.current !== lastCommittedRef.current) {
      lastCommittedRef.current = draftRef.current;
      commitRef.current(draftRef.current);
    }
  }, []);

  useEffect(() => {
    const currentDraft = draftRef.current;
    if (shouldAdoptServerValue(currentDraft, lastServerRef.current, serverValue, lastCommittedRef.current)) {
      lastCommittedRef.current = null;
      draftRef.current = serverValue;
      setDraft(serverValue);
    }
    lastServerRef.current = serverValue;
  }, [serverValue]);

  useEffect(() => {
    if (locked) cancel();
  }, [locked, cancel]);

  useEffect(
    () => () => {
      // Flush a pending edit on unmount (e.g. immediate tab switch)
      // instead of silently dropping it (Task 9). The diverged-draft
      // guard keeps StrictMode's simulated unmount from committing.
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
        if (draftRef.current !== lastServerRef.current && draftRef.current !== lastCommittedRef.current) {
          lastCommittedRef.current = draftRef.current;
          commitRef.current(draftRef.current);
        }
      }
    },
    [],
  );

  const change = useCallback(
    (value: string) => {
      draftRef.current = value;
      setDraft(value);
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => {
        timerRef.current = null;
        lastCommittedRef.current = draftRef.current;
        commitRef.current(draftRef.current);
      }, delay);
    },
    [delay],
  );

  return [draft, change, cancel, flush];
}
