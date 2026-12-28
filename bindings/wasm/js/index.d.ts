/** All spans are decoded UTF-8 byte offsets; they are not JS string indices. */
export interface ByteRange { start:number; end:number }
export interface Diagnostic { recordId:number|null; span:ByteRange; kind:string; detail:string }
export type ErrorCode = 'resource_limit'|'unsupported'|'invalid_pgn'|'cancelled'|'io'|'native_error'|'internal'|'invalid_utf8'|'invalid_options'|'incomplete_scan'|'invalid_game'|'not_initialized';
export class PgnVaultError extends Error { constructor(code:ErrorCode,message:string,diagnostics?:readonly Diagnostic[]); readonly code:ErrorCode; readonly diagnostics:readonly Diagnostic[]; }
export const isInitialized: () => boolean;
export function initialize(input?: string|URL|Request|Response|BufferSource|WebAssembly.Module):Promise<void>;
export const limits: Readonly<{inputBytes:number;jsonBytes:number;records:number;totalMoves:number;variationDepth:number}>;
export interface ParseOptions { tolerant?:boolean; allowIncomplete?:boolean; chess960?:boolean; publisherDialect?:boolean; annotationWords?:readonly string[] }
export type PgnInput = string | Uint8Array;
export type Termination = '1-0'|'0-1'|'1/2-1/2'|'*';
export interface Coverage { consumedBytes:number; committedRecords:number; incompleteRecords:number; errorRecords:number; decoderVerified:boolean; diagnostics:Diagnostic[];diagnosticCount:number }
export interface SplitRecord { id:number; range:ByteRange; precedingGap:ByteRange; status:'terminated'|'incomplete'|'recovered'; termination:Termination|null; text:string }
export interface SplitResult {records:SplitRecord[];trailingGap:ByteRange;coverage:Coverage}
export interface SourceTag {name:string;value:string;span:ByteRange}
export interface HeaderInspection {tags:SourceTag[];range:ByteRange|null;movetextRange:ByteRange|null;movetext:string;hasMovetext:boolean;diagnostics:Diagnostic[]}
export function split(pgn:PgnInput,options?:ParseOptions):SplitResult;
export function headers(pgn:PgnInput,options?:ParseOptions):HeaderInspection;
/** Shared ChessDB serde wire, deliberately not another game model. Optional metadata uses Facts. */
export type Fact<T> = {Value:T}|'Missing'|'Undecodable'|'Unsupported';
export type Score = 'WhiteWin'|'BlackWin'|'Draw'|'BothLost'|'Unfinished';
export interface Entity {id:number|null;name:string|null}
export interface PartialDate {year:number|null;month:number|null;day:number|null}
export interface GameHeader {id:number;white:Entity;black:Entity;event:Entity;site:Entity;date:PartialDate;white_elo:Fact<number>;black_elo:Fact<number>;result:Fact<Score>;eco:string|null;round:string|null;tags:Record<string,string>;mainline_plies:number}
export type Start = 'Standard'|{Fen:{fen:string;chess960:boolean}}|{Board96:number[]};
export interface Annotation {before:string[];after:string[];nags:number[]}
/** Every word is a canonical unsigned 16-bit moves2 value. Alternative lines replace this node's move. */
export interface MoveNode {word:number;annotation:Annotation;alternatives:Line[]}
export interface Line {initial_comments:string[];moves:MoveNode[]}
export interface Game {header:GameHeader;start:Start;line:Line}
export interface ParsedGame {game:Game;range:ByteRange;tags:SourceTag[];startFen:string;startBoard96:number[];termination:Termination|null}
export interface ParseResult {games:ParsedGame[];coverage:Coverage}
export function parse(pgn:PgnInput,options?:ParseOptions):ParseResult;
export function parseMovetext(movetext:PgnInput,fen:string,options?:ParseOptions):ParsedGame;
export interface WriteOptions {lineWidth?:number;lineEnding?:'lf'|'crlf'}
export function serialize(game:Game,options?:WriteOptions):string;
export function serializeMovetext(game:Game,options?:WriteOptions & {includeResult?:boolean}):string;

/** Strict native metadata normalization; invalid facts fail, missing Result stays Missing. */
export function headerFromTags(tags:Record<string,string>, mainlinePlies?:number):GameHeader;
