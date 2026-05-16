/// Voice reply flow:
/// record → transcribe → edit → generate draft → user approves → send
import { useState } from "react";
import { startRecording, stopRecording, generateDraft, approveAndSend } from "@/api/ipc";
import type { DraftResponse, TranscriptResponse } from "@/types";

type Step = "idle" | "recording" | "transcript" | "draft" | "sending" | "done" | "error";

interface Props {
  inReplyToMessageId?: string;
  onClose: () => void;
}

export function VoiceReply({ inReplyToMessageId, onClose }: Props) {
  const [step, setStep] = useState<Step>("idle");
  const [transcript, setTranscript] = useState<TranscriptResponse | null>(null);
  const [editedText, setEditedText] = useState("");
  const [draft, setDraft] = useState<DraftResponse | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleStartRecording() {
    setError(null);
    try {
      await startRecording();
      setStep("recording");
    } catch (e) {
      setError(String(e));
      setStep("error");
    }
  }

  async function handleStopRecording() {
    try {
      const t = await stopRecording();
      setTranscript(t);
      setEditedText(t.text);
      setStep("transcript");
    } catch (e) {
      setError(String(e));
      setStep("error");
    }
  }

  async function handleGenerateDraft() {
    if (!transcript) return;
    try {
      const d = await generateDraft({
        transcript_id: transcript.transcript_id,
        edited_transcript: editedText,
        in_reply_to_message_id: inReplyToMessageId,
      });
      setDraft(d);
      setStep("draft");
    } catch (e) {
      setError(String(e));
      setStep("error");
    }
  }

  async function handleSend() {
    if (!draft) return;
    setStep("sending");
    try {
      await approveAndSend({
        draft_id: draft.draft_id,
        account_id: draft.account_id,
        final_from: draft.from,
        final_to: draft.to,
        final_cc: [],
        final_subject: draft.subject,
        final_body: draft.body,
        user_confirmed: true, // explicit user action
      });
      setStep("done");
    } catch (e) {
      setError(String(e));
      setStep("error");
    }
  }

  return (
    <div style={{ padding: "1rem", maxWidth: 540 }}>
      <h3>Voice Reply</h3>

      {/* ASR backend banner */}
      {transcript && (
        <div
          style={{
            background: "#e8f5e9",
            border: "1px solid #a5d6a7",
            borderRadius: 4,
            padding: "0.4rem 0.75rem",
            fontSize: "0.8rem",
            marginBottom: "0.75rem",
          }}
        >
          Transcription: <strong>{transcript.backend}</strong>
        </div>
      )}

      {step === "idle" && (
        <button onClick={handleStartRecording}>Start Recording</button>
      )}

      {step === "recording" && (
        <div>
          <div style={{ color: "red", marginBottom: "0.5rem" }}>Recording…</div>
          <button onClick={handleStopRecording}>Stop & Transcribe</button>
        </div>
      )}

      {step === "transcript" && (
        <div>
          <label style={{ display: "block", marginBottom: "0.5rem", fontWeight: 600 }}>
            Transcript (edit before drafting)
          </label>
          <textarea
            value={editedText}
            onChange={(e) => setEditedText(e.target.value)}
            rows={6}
            style={{ width: "100%", padding: "0.4rem" }}
          />
          <div style={{ display: "flex", gap: "0.5rem", marginTop: "0.5rem" }}>
            <button onClick={handleGenerateDraft}>Generate Draft</button>
            <button onClick={onClose}>Cancel</button>
          </div>
        </div>
      )}

      {step === "draft" && draft && (
        <div>
          <p style={{ fontSize: "0.85rem", color: "#555" }}>
            Review the draft before sending. You are the sender — check all fields.
          </p>
          {draft.ai_modified && (
            <div
              style={{
                background: "#fff3e0",
                border: "1px solid #ffcc02",
                borderRadius: 4,
                padding: "0.4rem",
                fontSize: "0.8rem",
                marginBottom: "0.5rem",
              }}
            >
              AI modified the draft beyond your transcript.
            </div>
          )}
          <dl style={{ fontSize: "0.85rem" }}>
            <dt><strong>To</strong></dt>
            <dd>{draft.to.join(", ")}</dd>
            <dt><strong>Subject</strong></dt>
            <dd>{draft.subject}</dd>
            <dt><strong>Body</strong></dt>
            <dd>
              <pre style={{ whiteSpace: "pre-wrap", background: "#f5f5f5", padding: "0.5rem" }}>
                {draft.body}
              </pre>
            </dd>
          </dl>
          <div style={{ display: "flex", gap: "0.5rem" }}>
            <button onClick={handleSend} style={{ background: "#1976d2", color: "#fff", border: "none", borderRadius: 4, padding: "0.4rem 1rem", cursor: "pointer" }}>
              Send
            </button>
            <button onClick={onClose}>Cancel</button>
          </div>
        </div>
      )}

      {step === "sending" && <div>Sending…</div>}
      {step === "done" && <div style={{ color: "green" }}>Sent successfully.</div>}
      {step === "error" && (
        <div>
          <div style={{ color: "red", marginBottom: "0.5rem" }}>Error: {error}</div>
          <button onClick={onClose}>Close</button>
        </div>
      )}
    </div>
  );
}
