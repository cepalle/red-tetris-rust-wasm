// Records what the V2 (TypeScript) engine does, for the V3 tests to compare
// against. Copy it into a checkout of cepalle/red-tetris-react-ts and run
//   npx tsx generate.ts <this directory>
import fs from 'node:fs';
import { applyMove, createEmptyGrid, createInitialPlayerState, hasCollision, spawnNextPiece, tickPlayer, type MoveOutcome } from '@common/engine';
import { createRng, extendPieceStream, generateBag } from '@common/randomizer';
import { getPieceMatrix, getWallKicks } from '@common/srs';
import { BOARD_WIDTH, DEFAULT_ROOM_OPTIONS, type BotDifficulty, type CellType, type MoveAction, type PieceType, type PlayerEngineState, type RoomOptions, type RotationState } from '@common/types';
import { planBotActions } from '@server/BotAI';

const LETTERS = '.IJLOSTZGX';
const ACTIONS: Record<MoveAction, string> = { LEFT: 'left', RIGHT: 'right', DOWN: 'down', DROP: 'drop', ROT_CW: 'cw', ROT_CCW: 'ccw', ROT_180: '180', HOLD: 'hold' };
const board = (g: CellType[][]) => g.map((r) => r.map((c) => LETTERS[c]).join('')).join('/');
const seq = (() => { let n = 1; return () => n++; })();
const coverage = new Map<string, number>();
const count = (k: string) => coverage.set(k, (coverage.get(k) ?? 0) + 1);

function view(p: PlayerEngineState): Record<string, unknown> {
  const a = p.activePiece;
  return {
    board: board(p.grid),
    active: a ? [LETTERS[a.type], a.rot, a.pos.x, a.pos.y] : null,
    drawn: p.pieceIndex, hold: p.holdPiece ? LETTERS[p.holdPiece] : null, canHold: p.canHold,
    incoming: p.pendingGarbage.map((g) => [g.lines, g.holeX, g.remainingMs]),
    score: p.score, level: p.level, lines: p.lines, combo: p.combo, b2b: p.b2b,
    placed: p.piecesPlaced, sent: p.garbageSent,
    clocks: [p.gravityAccMs, p.lockTimerMs, p.lockResets],
    kick: p.lastMoveWasRotation ? p.lastKickIndex : null,
  };
}
// Only what a step changed, to keep the fixtures small
const changes = (from: PlayerEngineState, to: PlayerEngineState) => {
  const before = view(from);
  return Object.fromEntries(Object.entries(view(to)).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(before[k])));
};
const result = (o: MoveOutcome) => ({
  attack: o.outgoingGarbage,
  outcome: o.sprintCompleted ? 'sprint' : o.toppedOut ? 'toppedOut' : 'playing',
  fx: o.fxEvents.map((e) => {
    count(e.label ?? e.kind);
    if (e.kind === 'garbage_in' || e.kind === 'level_up') return [e.kind, e.amount];
    if (e.kind === 'hard_drop') return [e.kind];
    if (e.kind === 'ko' || e.kind === 'win') return [e.kind, e.label];
    return [e.kind, e.label, e.clearedRows, e.combo ?? 0, Boolean(e.b2b), e.amount, Boolean(e.isMini)];
  }),
});
const opt = (o: RoomOptions) => ({ mode: o.mode, startLevel: o.startLevel, garbage: o.garbageMode });
const streamOf = (seed: number, n: number) => extendPieceStream([], n, createRng(seed));
const fresh = (stream: PieceType[], o: RoomOptions) =>
  spawnNextPiece(createInitialPlayerState({ id: 'p', name: 'P', isMaster: true, isBot: false, status: 'playing', startLevel: o.startLevel }), stream).player;

// 1. Randomizer, shapes and kicks
const rng = [0, 1, 1337, 4294967295].map((seed) => { const r = createRng(seed); return { seed, values: Array.from({ length: 8 }, () => r() * 4294967296) }; });
const bags = [7, 42, 2026].map((seed) => ({ seed, pieces: streamOf(seed, 70).map((p) => LETTERS[p]).join('') }));
const shapes: unknown[] = []; const kicks: unknown[] = [];
for (const t of [1, 2, 3, 4, 5, 6, 7] as PieceType[]) for (const r of [0, 1, 2, 3] as RotationState[]) {
  const cells: number[][] = [];
  getPieceMatrix(t, r).forEach((row, y) => row.forEach((v, x) => { if (v) cells.push([x, y]); }));
  shapes.push([LETTERS[t], r, cells]);
  for (const [turn, d] of [['cw', 1], ['180', 2], ['ccw', 3]] as const) kicks.push([LETTERS[t], r, turn, getWallKicks(t, r, ((r + d) % 4) as RotationState)]);
}

// 2. Whole games: bot-quality play with fumbling, ticks and garbage
function playGame(seed: number, options: RoomOptions, maxPieces: number, skill: BotDifficulty) {
  const stream = streamOf(seed, 700); const r = createRng(seed ^ 0x5eed); let p = fresh(stream, options);
  const start = view(p); const steps: unknown[] = []; let id = 1;
  const apply = (input: unknown, o: MoveOutcome) => { steps.push([input, changes(p, o.player), result(o)]); p = o.player; };
  const move = (a: MoveAction) => apply(ACTIONS[a], applyMove(p, a, stream, options, seq));
  while (p.status === 'playing' && p.piecesPlaced < maxPieces) {
    if (options.garbageMode !== 'off' && r() < 0.14) {
      const g = { id: id++, lines: 1 + Math.floor(r() * (r() < 0.1 ? 11 : 4)), holeX: Math.floor(r() * 10), remainingMs: 500, fromName: 'x' };
      p = { ...p, pendingGarbage: [...p.pendingGarbage, g] }; steps.push([['garbage', g.lines, g.holeX, g.remainingMs]]);
    }
    if (r() < 0.12) for (let i = 0; i < 6 && p.status === 'playing'; i++) move((['LEFT', 'RIGHT', 'DOWN', 'ROT_CW', 'ROT_CCW', 'ROT_180', 'HOLD'] as MoveAction[])[Math.floor(r() * 7)]);
    const plan = planBotActions(p, stream, skill, r); const settle = r() < 0.15;
    for (const a of plan) {
      if (p.status !== 'playing') break;
      if (a === 'DROP' && settle) { const n = p.piecesPlaced; while (p.status === 'playing' && p.piecesPlaced === n) apply(['tick', 250], tickPlayer(p, 250, stream, options, seq)); }
      else move(a);
      if (p.status === 'playing' && r() < 0.35) apply(['tick', 50], tickPlayer(p, 50, stream, options, seq));
    }
  }
  return { options: opt(options), pieces: stream.slice(0, p.pieceIndex + 8).map((x) => LETTERS[x]).join(''), start, steps };
}
const O = (o: Partial<RoomOptions>): RoomOptions => ({ ...DEFAULT_ROOM_OPTIONS, ...o });
const games = [
  playGame(1, O({}), 70, 'master'), playGame(2, O({ garbageMode: 'indestructible' }), 60, 'hard'),
  playGame(3, O({ mode: 'sprint', garbageMode: 'off' }), 160, 'master'), playGame(4, O({ mode: 'marathon', garbageMode: 'off', startLevel: 9 }), 90, 'master'),
  playGame(5, O({ startLevel: 18 }), 60, 'medium'), playGame(6, O({}), 80, 'easy'),
];

// 3. Contrived positions: a turn, then a drop, on random stacks (T-spins, kicks, B2B, perfect clears)
const situations: unknown[] = []; const r = createRng(99); const wanted = new Map<string, number>();
for (let tries = 0; tries < 400000 && situations.length < 420; tries++) {
  const type = (r() < 0.75 ? 6 : 1 + Math.floor(r() * 7)) as PieceType; const grid = createEmptyGrid(20); const h = 2 + Math.floor(r() * 5);
  const density = 0.55 + r() * 0.42;
  for (let y = 24 - h; y < 24; y++) for (let x = 0; x < BOARD_WIDTH; x++) if (r() < density) grid[y][x] = 8;
  const rot = Math.floor(r() * 4) as RotationState; const pos = { x: Math.floor(r() * 11) - 1, y: 23 - Math.floor(r() * (h + 3)) };
  if (hasCollision(grid, type, rot, pos)) continue;
  const stream = streamOf(tries, 14); const options = O({ startLevel: 1 + Math.floor(r() * 3) });
  let p: PlayerEngineState = { ...fresh(stream, options), grid, activePiece: { type, rot, pos }, grounded: hasCollision(grid, type, rot, { x: pos.x, y: pos.y + 1 }), b2b: r() < 0.5, combo: Math.floor(r() * 9) - 1, lines: Math.floor(r() * 12) };
  const start = view(p); const steps: unknown[] = []; let label = 'none';
  for (const a of [(['ROT_CW', 'ROT_CCW', 'ROT_180'] as MoveAction[])[Math.floor(r() * 3)], 'DROP'] as MoveAction[]) {
    const o = applyMove(p, a, stream, options, seq); steps.push([ACTIONS[a], changes(p, o.player), (() => { for (const e of o.fxEvents) if (e.clearedRows) label = `${e.label}${e.b2b ? '+B2B' : ''}`; return result(o); })()]); p = o.player;
  }
  const limit = label === 'none' ? 60 : 24; const seen = wanted.get(label) ?? 0;
  if (seen >= limit) continue; wanted.set(label, seen + 1);
  situations.push({ options: opt(options), pieces: stream.map((x) => LETTERS[x]).join(''), start, steps });
}

// 4. Bot decisions
const bots: unknown[] = [];
(['easy', 'medium', 'hard', 'master'] as BotDifficulty[]).forEach((difficulty, i) => {
  const stream = streamOf(500 + i, 60); let p = fresh(stream, O({})); const rr = createRng(900 + i);
  for (let n = 0; n < 25 && p.status === 'playing'; n++) {
    const seed = Math.floor(rr() * 4294967296); const state = view(p); const plan = planBotActions(p, stream, difficulty, createRng(seed));
    bots.push({ difficulty, seed, pieces: stream.map((x) => LETTERS[x]).join(''), state, plan: plan.map((a) => ACTIONS[a]) });
    for (const a of plan) p = applyMove(p, a, stream, O({}), seq).player;
  }
});

const out = process.argv[2];
for (const [name, data] of Object.entries({ basics: { rng, bags, shapes, kicks }, games, situations, bots })) {
  fs.writeFileSync(`${out}/${name}.json`, JSON.stringify(data));
  console.log(name, (fs.statSync(`${out}/${name}.json`).size / 1024).toFixed(0) + 'kB', Array.isArray(data) ? data.length : '');
}
console.log(games.map((g) => g.steps.length).join(' '), JSON.stringify(Object.fromEntries([...coverage].sort())), JSON.stringify(Object.fromEntries(wanted)));
