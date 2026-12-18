// Команды виртуальной машины и склейка частых пар команд.
use super::*;

// ---------- команды ----------
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub(super) enum Op {
    Undef, Null, True, False, Int, Const, Load, Store, Tee, LoadUp, StoreUp, TeeUp, Bin, Un, ToNum, Inc, Dec,
    Jmp, JF, JT, JFK, JTK, JNK, GetProp, SetProp, GetElem, SetElem, UpdProp, UpdElem, Dup, Dup2, Pop,
    MethodGet, MethodGetE, Regex, Call, CallM, New, Ret, RetU, Closure, MkArr, NewObj, InitProp, InitElem, InitAcc, InitAccE, This, Unsup, ProtoOf, SGetP, SGetE, SSetP, SSetE, ArrPush, ArrSpread, ObjSpread, InitMeth, InitMethE, ClsExt, SuperCall, Yield, GenStart, YieldStar, ChkRet, TplObj, ObjRest, ArrRest, IterRest, NewTarget, SetNT, EvalCall,
    OptJ, DefJ, GGet, GSet, IterKeys, IterVals, IterNext, IterEnd, TryPush, TryPop, Throw, DelProp, DelElem, Nip, ToKey, PrivChk, ImpGet,
    // склеенные пары
    LL, LBin, IBin, BinJF, IncL, DecL, LBinJF, IBinJF, SetElemP, SetPropP, LLGetElem, LGetProp, LLSetElemP, UGetProp,
}
// команда по номеру (чтение кэша кода): номера идут подряд до последней команды в списке
pub(super) fn op_from(x: u8) -> Option<Op> { if x <= Op::UGetProp as u8 { Some(unsafe { std::mem::transmute::<u8, Op>(x) }) } else { None } }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Ins { pub(super) op: Op, pub(super) a: u32, pub(super) b: u32 }

pub(super) const OPS: [&str; 42] = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "&", "|", "^", "<<", ">>", ">>>",
    "&&", "||", "??", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--", "!", "typeof", "~", "void", "in", "instanceof", "**"];
pub(super) fn opi(s: &str) -> Option<u32> { OPS.iter().position(|o| *o == s).map(|i| i as u32) }

#[derive(Clone)]
pub(super) enum K { F(f64), S(String), Big(i128) }
// склейка частых пар команд в одну (не через метку перехода)
pub(super) fn fuse(f: &mut FnOut) {
    let tgt: FxHashSet<u32> = f.labels.iter().copied().collect();
    let c = &f.code; let mut out: Vec<Ins> = Vec::with_capacity(c.len()); let mut map = vec![0u32; c.len() + 1];
    let mut i = 0;
    while i < c.len() {
        map[i] = out.len() as u32;
        let free = |k: usize| k < c.len() && !tgt.contains(&(k as u32));
        let (x, y, z) = (c[i], if free(i + 1) { Some(c[i + 1]) } else { None }, if free(i + 1) && free(i + 2) { Some(c[i + 2]) } else { None });
        let ins = |op, a| Ins { op, a, b: 0 }; let ins2 = |op, a, b| Ins { op, a, b };
        let got = match (x.op, y, z) {
            (Op::LBin, Some(Ins { op: Op::JF, a, .. }), _) => Some((ins2(Op::LBinJF, a, x.a), 2)),
            (Op::IBin, Some(Ins { op: Op::JF, a, .. }), _) => Some((ins2(Op::IBinJF, a, x.a), 2)),
            (Op::SetElem, Some(Ins { op: Op::Pop, .. }), _) => Some((ins(Op::SetElemP, 0), 2)),
            (Op::SetProp, Some(Ins { op: Op::Pop, .. }), _) => Some((ins(Op::SetPropP, x.a), 2)),
            (Op::Tee, Some(Ins { op: Op::Pop, .. }), _) => Some((ins(Op::Store, x.a), 2)),
            (Op::LL, Some(Ins { op: Op::GetElem, .. }), _) => Some((ins2(Op::LLGetElem, x.a >> 16, x.a & 0xffff), 2)),
            (Op::LL, Some(Ins { op: Op::SetElemP, .. }), _) => Some((ins2(Op::LLSetElemP, x.a >> 16, x.a & 0xffff), 2)),
            (Op::Load, Some(Ins { op: Op::GetProp, a, .. }), _) => Some((ins2(Op::LGetProp, x.a, a), 2)),
            (Op::LoadUp, Some(Ins { op: Op::GetProp, a, .. }), _) => Some((ins2(Op::UGetProp, x.a, a), 2)),
            (Op::Load, Some(Ins { op: Op::Inc, .. }), Some(Ins { op: Op::Store, a, .. })) if a == x.a => Some((ins(Op::IncL, a), 3)),
            (Op::Load, Some(Ins { op: Op::Dec, .. }), Some(Ins { op: Op::Store, a, .. })) if a == x.a => Some((ins(Op::DecL, a), 3)),
            (Op::Load, Some(Ins { op: Op::Bin, a , .. }), _) if x.a < 1 << 24 => Some((ins(Op::LBin, x.a << 8 | a), 2)),
            (Op::Int, Some(Ins { op: Op::Bin, a , .. }), _) if x.a < 1 << 24 => Some((ins(Op::IBin, x.a << 8 | a), 2)),
            (Op::Bin, Some(Ins { op: Op::JF, a , .. }), _) if a < 1 << 24 => Some((ins(Op::BinJF, a << 8 | x.a), 2)),
            (Op::Store, Some(Ins { op: Op::Load, a , .. }), _) if a == x.a => Some((ins(Op::Tee, a), 2)),
            (Op::Load, Some(Ins { op: Op::Load, a , .. }), Some(z)) if x.a < 1 << 16 && a < 1 << 16 && z.op != Op::Bin => Some((ins(Op::LL, x.a << 16 | a), 2)),
            _ => None,
        };
        match got { Some((n, k)) => { out.push(n); i += k; } None => { out.push(x); i += 1; } }
    }
    map[c.len()] = out.len() as u32;
    for l in f.labels.iter_mut() { *l = map[*l as usize]; }
    f.code = out;
}
