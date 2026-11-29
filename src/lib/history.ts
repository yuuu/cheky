/**
 * Linear undo/redo history of snapshots.
 * The current state is always `entries[index]`; pushing after an undo drops the redo branch.
 */
export class History<T> {
  private entries: T[] = [];
  private index = -1;

  /** Discard everything and start over from `initial`. */
  reset(initial: T) {
    this.entries = [initial];
    this.index = 0;
  }

  /** Record a new current state. */
  push(state: T) {
    this.entries = this.entries.slice(0, this.index + 1);
    this.entries.push(state);
    this.index = this.entries.length - 1;
  }

  /** Step back; returns the state to restore, or undefined if there is nothing to undo. */
  undo(): T | undefined {
    if (!this.canUndo()) return undefined;
    return this.entries[--this.index];
  }

  /** Step forward; returns the state to restore, or undefined if there is nothing to redo. */
  redo(): T | undefined {
    if (!this.canRedo()) return undefined;
    return this.entries[++this.index];
  }

  canUndo(): boolean {
    return this.index > 0;
  }

  canRedo(): boolean {
    return this.index < this.entries.length - 1;
  }
}
