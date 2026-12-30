// A position report on top of the latest snapshot (no Tauri, so it is tested).
export type Position = { uri: string; position_ms: number; position_at_ms: number };

type Movable = { track: { uri: string } | null; position_ms: number; position_at_ms: number };

/** The snapshot moved to the reported position. Null when the report is for
 *  another track, or there is no snapshot yet: the next one has it. */
export function movePosition<S extends Movable>(latest: S | null, p: Position): S | null {
  if (!latest || (latest.track?.uri ?? "") !== p.uri || p.position_at_ms < latest.position_at_ms) return null;
  return { ...latest, position_ms: p.position_ms, position_at_ms: p.position_at_ms };
}
