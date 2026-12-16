// Номера встроенных функций.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Nat {
    Log, M1(u8), Max, Min, Pow, Random, Imul, Atan2, Hypot,
    CharCodeAt, IndexOf, LastIndexOf, Slice, Substring, Substr, ToLower, ToUpper, Trim, TrimStart, TrimEnd, CharAt, StartsWith, EndsWith, Includes,
    PadStart, PadEnd, Repeat, CodePointAt, At, LocaleCompare, Concat, Normalize, StrValue, SValueOf, SToLocLower, SToLocUpper, StrIter, FromCharCode, FromCodePoint,
    Match, MatchAll, Replace, ReplaceAll, Split, Search,
    ReTest, ReExec, ReToString, ReSym(u8), ReStrNext, ReFlagGet(u8), ReFlagsGet, ReSourceGet, ReEscape,
    Push, Pop, Shift, Unshift, Splice, Join, Reverse, Sort, ForEach, Map, Filter, Reduce, ReduceRight, ASome, Every, Find, FindIndex, FindLast, FindLastIndex,
    Fill, ToSorted, ToReversed, ToSpliced, ArrWith, Keys, Values, Entries, Flat, FlatMap, ArrToString, IsArray, ArrFrom, ArrOf, ACat, SIndexOf, SLastIndexOf, SIncludes, SSlice, SAt,
    OKeys, OValues, OEntries, OAssign, OCreate, ODefProp, ODefProps, OGetDesc, OGetDescs, OGetNames, OGetSyms, OGetProto, OSetProto, ProtoGet, ProtoSet, FRestrictGet, FRestrictSet, RApply, RConstruct, RGet, RSet, RHas, RDelete, ROwnKeys, RDefProp, RGetDesc, RGetProto, RSetProto, RIsExt, RPrevExt, OIs, OFreeze(u8), OIsFrozen(u8), OFromEntries, OGroupBy,
    HasOwn, ObjHasOwn, TplStr, WithObj, WithFind, WithGet, WithSet, StructClone, OToString, ValueOf, IsProtoOf, PropIsEnum, NumValueOf, BoolValueOf, ODefAcc(bool), OLookupAcc(bool), OToLocale,
    FCall, FApply, FBind, FToString, RetGlobal, Noop,
    SymKeyFor, IsWF, ToWF, StrHtml(u8), NToString, ToFixed, NToPrec, NToExp, NIsSafe, NIsFinite, NIsNaN, NIsInt, ParseInt, ParseFloat, GIsNaN, GIsFinite, BoolToString,
    ObjectCtor, ArrayCtor, StringCtor, NumberCtor, BooleanCtor, FunctionCtor, RegExpCtor, ErrCtor(u8), SymbolCtor, MapCtor(bool), WMapCtor(bool), MGroupBy, DateCtor,
    SymFor, SymToString, SymDesc, SymValueOf, SymToPrim, ErrToString,
    MB(u8), MGetOrInsert, MGetOrInsertComputed, MGet, MSet, MHas, MDelete, MClear, MForEach, MKeys, MValues, MEntries, MSize, SAdd, SUnion, SInter, SDiff, SSymDiff, SSubset, SSuperset, SDisjoint,
    ItNext, RetThis, SpeciesGet, JParse, JStringify, DateNow, DateM(u8), EncURI(bool), DecURI, LogErr, Escape, Unescape,
    GSlot(u32, u32), GSlotSet(u32, u32), ModGet(u32, u32),
    PromiseCtor, PThen, PCatch, PFinally, PResolveS, PRejectS, PAll(u8), PWithResolvers, PTry, PFn(u8), QueueMicro, SetTimer(u8), ClearTimer, PerfNow, IdleLeft,
    ABufCtor, ABufLen, ABufSlice, ABufIsView, ABufResize, ABufResizable, ABufMaxLen, ABufDetached, ABufTransfer(bool), TAToSorted, TAToReversed, TAWith, TACtor(u8), TAFrom(u8), TAOf(u8), TALen, TAByteLen, TAByteOff, TABuf, TASet, TASub, DVCtor, DVGet(u8), DVSet(u8),
    TEncCtor, TDecCtor, TEncode, TDecode, Btoa, Atob, CopyWithin,
    HostParse, HostExec, HostExecModule, HostImportMap, HostFetch, HostFetchAsync, HostConstruct, HostSetProto, HostLayoutRect, Eval, ImportMeta, ImportDyn, ImportRun,
    BigCtor, BigToString, BigValueOf, BigAsN(bool),
    GenNext(u8), AsyncStep(bool), AgStep(bool), AgRet(bool), StrRaw, ProxyCtor, ProxyRevocable, ProxyRevoke,
    // DisposableStack, AsyncDisposableStack, SuppressedError, Error.isError (dispose.rs)
    Disp(u8),
    IterCtor, IterM(u8), IterF(u8), IterAcc(u8), HelpNext(u8),
}
