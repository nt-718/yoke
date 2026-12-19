import Yoke.Activity.Codec

def main : IO Unit := do
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  repeat
    let line ← stdin.getLine
    if line.isEmpty then break
    if line.trimAscii.isEmpty then continue
    match Lean.Json.parse line >>= Yoke.Activity.runCase with
    | .ok result => stdout.putStrLn result.compress
    | .error message => throw (IO.userError message)
