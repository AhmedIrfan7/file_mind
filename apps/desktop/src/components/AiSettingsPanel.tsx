import { useState } from "react";

import { getAiStatus, setAiSettings } from "../lib/atlas";
import { useAiStore } from "../store/aiStore";
import type { AiSettings } from "../types";
import Button from "./ui/Button";
import Input from "./ui/Input";
import Panel from "./ui/Panel";

export default function AiSettingsPanel() {
  const settings = useAiStore((s) => s.settings);
  const setSettings = useAiStore((s) => s.setSettings);
  const status = useAiStore((s) => s.status);
  const setStatus = useAiStore((s) => s.setStatus);
  const setError = useAiStore((s) => s.setError);
  // Local draft only for the cloud sub-form, which has its own explicit Save
  // button; the chat-model dropdown below applies immediately and reads
  // straight from the store, so it never needs a separate draft copy that
  // could drift out of sync with settings loading asynchronously.
  const [draft, setDraft] = useState<AiSettings>(settings);
  const [saved, setSaved] = useState(false);
  const [open, setOpen] = useState(false);

  function update(patch: Partial<AiSettings>) {
    setDraft((d) => ({ ...d, ...patch }));
    setSaved(false);
  }

  async function save(next: AiSettings) {
    try {
      await setAiSettings(next);
    } catch (err: unknown) {
      setError(`Could not save AI settings: ${String(err)}`);
      return;
    }
    setSettings(next);
    setSaved(true);
    // The status banner's "no chat model configured" warning is derived from
    // a snapshot taken at mount; without this, saving a chat model here
    // would leave that warning visibly stale until the next embed finishes.
    getAiStatus()
      .then(setStatus)
      .catch(() => undefined);
  }

  const chatModelOptions = (status?.installed_models ?? []).filter(
    (m) => !m.startsWith(status?.embedding_model ?? "\0"),
  );

  return (
    <div className="mb-6">
      <label className="flex items-center gap-2 text-sm mb-2">
        <span className="text-[color:var(--color-atlas-muted)]">Local chat model:</span>
        <select
          value={settings.chat_model ?? ""}
          onChange={(e) => void save({ ...settings, chat_model: e.target.value || null })}
          className="rounded-lg border border-[color:var(--color-atlas-border)] bg-transparent px-2 py-1 text-sm transition-colors focus:outline-none focus:border-[color:var(--color-atlas-accent)]"
        >
          <option value="">None (free text only)</option>
          {chatModelOptions.map((m) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
        </select>
      </label>

      {!open ? (
        <button
          type="button"
          onClick={() => {
            setDraft(settings);
            setOpen(true);
          }}
          className="text-xs text-[color:var(--color-atlas-muted)] hover:text-[color:var(--color-atlas-fg)]"
        >
          Cloud AI settings {settings.cloud_enabled ? "(enabled)" : "(off)"}
        </button>
      ) : (
        <Panel className="p-4 mt-2">
          <div className="flex items-center justify-between mb-3">
            <p className="text-sm font-medium">Cloud AI</p>
            <button
              type="button"
              onClick={() => setOpen(false)}
              className="text-xs text-[color:var(--color-atlas-muted)] hover:text-[color:var(--color-atlas-fg)]"
            >
              Close
            </button>
          </div>
          <p className="text-xs text-[color:var(--color-atlas-muted)] mb-4">
            Off by default. Nothing is ever sent off this machine unless you enable this and confirm
            each request individually. Only the text you type goes out, never file names or paths.
          </p>

          <label className="flex items-center gap-2 text-sm mb-3 cursor-pointer">
            <input
              type="checkbox"
              checked={draft.cloud_enabled}
              onChange={(e) => update({ cloud_enabled: e.target.checked })}
              className="accent-[color:var(--color-atlas-accent)]"
            />
            Enable cloud AI as an option
          </label>

          {draft.cloud_enabled && (
            <div className="space-y-2">
              <Input
                type="text"
                placeholder="Base URL (e.g. https://api.openai.com/v1)"
                value={draft.cloud_base_url ?? ""}
                onChange={(e) => update({ cloud_base_url: e.target.value })}
                className="w-full"
              />
              <Input
                type="text"
                placeholder="Model (e.g. gpt-4o-mini)"
                value={draft.cloud_model ?? ""}
                onChange={(e) => update({ cloud_model: e.target.value })}
                className="w-full"
              />
              <Input
                type="password"
                placeholder="API key"
                value={draft.cloud_api_key ?? ""}
                onChange={(e) => update({ cloud_api_key: e.target.value })}
                className="w-full"
              />
            </div>
          )}

          <div className="flex items-center gap-3 mt-3">
            <Button
              variant="primary"
              size="sm"
              // The draft was copied when this panel opened; the chat-model
              // dropdown above saves immediately and may have changed since,
              // so the live value wins rather than being reverted.
              onClick={() => void save({ ...draft, chat_model: settings.chat_model })}
            >
              Save
            </Button>
            {saved && <span className="text-xs text-[color:var(--color-atlas-muted)]">Saved.</span>}
          </div>
        </Panel>
      )}
    </div>
  );
}
