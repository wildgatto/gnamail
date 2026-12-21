import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AccountRecord } from "../../types/mail";

export type ThemeMode = "system" | "light" | "dark";

interface SettingsModalProps {
  accounts: AccountRecord[];
  theme: ThemeMode;
  onChangeTheme: (theme: ThemeMode) => void;
  alwaysLoadRemoteImages: boolean;
  onChangeAlwaysLoadRemoteImages: (value: boolean) => void;
  undoSendDelaySec: number;
  onChangeUndoSendDelaySec: (seconds: number) => void;
  onClose: () => void;
  onAccountsChanged: () => Promise<void>;
  onToast: (msg: string) => void;
}

interface AccountEditorProps {
  account: AccountRecord;
  onSaved: () => Promise<void>;
  onRemoved: () => Promise<void>;
  onToast: (msg: string) => void;
}

function AccountEditor({
  account,
  onSaved,
  onRemoved,
  onToast,
}: AccountEditorProps) {
  const [displayName, setDisplayName] = useState(account.display_name);
  const [smtpHost, setSmtpHost] = useState(account.smtp_host);
  const [smtpPort, setSmtpPort] = useState(account.smtp_port);
  const [caldavUrl, setCaldavUrl] = useState(account.caldav_url);
  const [signature, setSignature] = useState(account.signature);
  const [saving, setSaving] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSave = async () => {
    setSaving(true);
    setError(null);
    try {
      await invoke("update_account_settings", {
        accountId: account.id,
        displayName,
        smtpHost,
        smtpPort,
        caldavUrl,
        signature,
      });
      await onSaved();
      onToast(`Saved settings for ${account.email}`);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleRemove = async () => {
    setRemoving(true);
    setError(null);
    try {
      await invoke("remove_account", { accountId: account.id });
      await onRemoved();
      onToast(`Removed ${account.email}`);
    } catch (err) {
      setError(String(err));
    } finally {
      setRemoving(false);
      setConfirmRemove(false);
    }
  };

  return (
    <div className="rounded-lg border border-slate-200 p-3 dark:border-slate-700">
      <div className="mb-2 flex items-center justify-between">
        <div className="min-w-0">
          <div className="truncate text-xs font-semibold text-slate-900 dark:text-slate-100">
            {account.email}
          </div>
          <div className="text-[10px] uppercase tracking-wide text-slate-500 dark:text-slate-400">
            {account.provider}
          </div>
        </div>
        {!confirmRemove ? (
          <button
            type="button"
            onClick={() => setConfirmRemove(true)}
            className="rounded px-2 py-0.5 text-[11px] text-red-600 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950/50"
          >
            Remove
          </button>
        ) : (
          <div className="flex items-center gap-1.5 text-[11px]">
            <button
              type="button"
              onClick={() => setConfirmRemove(false)}
              className="rounded px-2 py-0.5 text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={removing}
              onClick={() => void handleRemove()}
              className="rounded bg-red-600 px-2 py-0.5 font-medium text-white hover:bg-red-700 disabled:opacity-60"
            >
              {removing ? "Removing..." : "Confirm"}
            </button>
          </div>
        )}
      </div>

      <div className="grid grid-cols-1 gap-2 text-xs sm:grid-cols-2">
        <div>
          <label className="mb-0.5 block text-[11px] text-slate-500 dark:text-slate-400">
            Display Name
          </label>
          <input
            type="text"
            value={displayName}
            onChange={(e) => setDisplayName(e.target.value)}
            className="w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
        </div>
        <div>
          <label className="mb-0.5 block text-[11px] text-slate-500 dark:text-slate-400">
            CalDAV URL
          </label>
          <input
            type="text"
            value={caldavUrl}
            onChange={(e) => setCaldavUrl(e.target.value)}
            placeholder="https://caldav.example.com/dav/"
            className="w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
        </div>
        <div>
          <label className="mb-0.5 block text-[11px] text-slate-500 dark:text-slate-400">
            SMTP Host
          </label>
          <input
            type="text"
            value={smtpHost}
            onChange={(e) => setSmtpHost(e.target.value)}
            className="w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
        </div>
        <div>
          <label className="mb-0.5 block text-[11px] text-slate-500 dark:text-slate-400">
            SMTP Port
          </label>
          <input
            type="number"
            value={smtpPort}
            onChange={(e) => setSmtpPort(Number(e.target.value) || 465)}
            className="w-full rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
          />
        </div>
      </div>

      <div className="mt-2 text-xs">
        <label className="mb-0.5 block text-[11px] text-slate-500 dark:text-slate-400">
          Signature
        </label>
        <textarea
          rows={2}
          value={signature}
          onChange={(e) => setSignature(e.target.value)}
          placeholder="Best regards, ..."
          className="w-full resize-y rounded border border-slate-300 bg-white px-2 py-1 text-slate-900 focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
        />
      </div>

      {error && (
        <p className="mt-1.5 text-[11px] text-red-600 dark:text-red-400">
          {error}
        </p>
      )}

      <div className="mt-2 flex justify-end">
        <button
          type="button"
          disabled={saving}
          onClick={() => void handleSave()}
          className="rounded bg-blue-600 px-3 py-1 text-[11px] font-medium text-white hover:bg-blue-700 disabled:opacity-60"
        >
          {saving ? "Saving..." : "Save Account"}
        </button>
      </div>
    </div>
  );
}

export function SettingsModal({
  accounts,
  theme,
  onChangeTheme,
  alwaysLoadRemoteImages,
  onChangeAlwaysLoadRemoteImages,
  undoSendDelaySec,
  onChangeUndoSendDelaySec,
  onClose,
  onAccountsChanged,
  onToast,
}: SettingsModalProps) {
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
      <div className="flex max-h-[85vh] w-full max-w-xl flex-col rounded-lg border border-slate-200 bg-white shadow-2xl dark:border-slate-700 dark:bg-slate-900">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-3 dark:border-slate-800">
          <h2 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
            Settings
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded px-2 py-0.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800"
          >
            Close
          </button>
        </div>

        <div className="flex-1 space-y-5 overflow-y-auto p-5">
          <section>
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
              Appearance
            </h3>
            <div className="flex gap-2">
              {(["system", "light", "dark"] as ThemeMode[]).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => onChangeTheme(mode)}
                  className={`flex-1 rounded border px-3 py-1.5 text-xs font-medium capitalize ${
                    theme === mode
                      ? "border-blue-600 bg-blue-50 text-blue-700 dark:bg-blue-950/60 dark:text-blue-200"
                      : "border-slate-300 text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                  }`}
                >
                  {mode}
                </button>
              ))}
            </div>
          </section>

          <section>
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
              Undo Send Delay
            </h3>
            <div className="flex gap-2">
              {[0, 5, 10].map((sec) => (
                <button
                  key={sec}
                  type="button"
                  onClick={() => onChangeUndoSendDelaySec(sec)}
                  className={`flex-1 rounded border px-3 py-1.5 text-xs font-medium ${
                    undoSendDelaySec === sec
                      ? "border-blue-600 bg-blue-50 text-blue-700 dark:bg-blue-950/60 dark:text-blue-200"
                      : "border-slate-300 text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                  }`}
                >
                  {sec === 0 ? "Off (0s)" : `${sec}s`}
                </button>
              ))}
            </div>
          </section>

          <section>
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
              Privacy
            </h3>
            <label className="flex cursor-pointer items-center justify-between gap-3 rounded-lg border border-slate-200 p-3 text-xs dark:border-slate-700">
              <div>
                <div className="font-medium text-slate-900 dark:text-slate-100">
                  Always load remote images
                </div>
                <div className="text-[11px] text-slate-500 dark:text-slate-400">
                  Automatically display external images in emails without showing the blocked-images banner.
                </div>
              </div>
              <input
                type="checkbox"
                checked={alwaysLoadRemoteImages}
                onChange={(e) => onChangeAlwaysLoadRemoteImages(e.target.checked)}
                className="h-4 w-4 rounded border-slate-300 text-blue-600 focus:ring-blue-500"
              />
            </label>
          </section>

          <section>
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
              Accounts
            </h3>
            {accounts.length === 0 ? (
              <p className="text-xs text-slate-500 dark:text-slate-400">
                No accounts configured yet.
              </p>
            ) : (
              <div className="space-y-3">
                {accounts.map((acct) => (
                  <AccountEditor
                    key={acct.id}
                    account={acct}
                    onSaved={onAccountsChanged}
                    onRemoved={onAccountsChanged}
                    onToast={onToast}
                  />
                ))}
              </div>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}
