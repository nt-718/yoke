import { useEffect, useState } from "react";

/** 承認カードと同じ間（sessions/ApprovalCard.tsx の GUARD_MS） */
const GUARD_MS = 600;

/** 押した所に別のボタンが出るとき、続けて押した指が当たらないように、出てから少し待って押せるようにする（DEC-20261226-phone-fewer-taps） */
export function useArmed(shown: boolean): boolean {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!shown) return setArmed(false);
    const t = setTimeout(() => setArmed(true), GUARD_MS);
    return () => clearTimeout(t);
  }, [shown]);
  return shown && armed;
}
