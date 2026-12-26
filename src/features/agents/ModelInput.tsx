import { useId } from "react";
import { tr } from "../../shared/i18n";
import { MODEL_ALIASES } from "../../shared/models";
import { Field } from "../../shared/ui";

/** 候補はClaude Codeの別名。既定は空のままにし、独自のモデル名もそのまま表示する。 */
export function ModelInput({ value, onChange, defaultModel, codex = false }: {
  value: string;
  onChange: (value: string) => void;
  defaultModel: string | null;
  codex?: boolean;
}) {
  const id = useId();
  const placeholder = defaultModel
    ? tr(`既定（${defaultModel}）`, `Default (${defaultModel})`)
    : tr("既定（CLIの設定）", "Default (CLI setting)");
  return (
    <Field label={tr("モデル", "Model")} hint={tr("空欄で既定のモデルを使います", "Leave blank to use the default model")}>
      <input list={codex ? undefined : id} value={value} onChange={(e) => onChange(e.target.value)} placeholder={placeholder} spellCheck={false} />
      {!codex && (
        <datalist id={id}>
          {MODEL_ALIASES.map((model) => <option key={model} value={model} />)}
        </datalist>
      )}
    </Field>
  );
}
