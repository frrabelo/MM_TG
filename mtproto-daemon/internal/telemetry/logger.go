package telemetry

import (
	"fmt"
	"regexp"
	"runtime/debug"
	"sync"
	"sync/atomic"
	"time"
)

type DebugEvent struct {
	Seq       uint64         `json:"seq"`
	TsUTC     string         `json:"ts_utc"`
	Level     string         `json:"level"`
	Origin    string         `json:"origin"`
	TraceID   string         `json:"trace_id,omitempty"`
	JobID     string         `json:"job_id,omitempty"`
	MountID   string         `json:"mount_id,omitempty"`
	DCID      int            `json:"dc_id,omitempty"`
	ChatID    int64          `json:"chat_id,omitempty"`
	TopicID   int64          `json:"topic_id,omitempty"`
	MsgID     int64          `json:"msg_id,omitempty"`
	ErrorCode string         `json:"error_code,omitempty"`
	LatencyMs uint64         `json:"latency_ms,omitempty"`
	Message   string         `json:"message"`
	Context   map[string]any `json:"context,omitempty"`
}

var (
	rxBearer  = regexp.MustCompile(`(?i)(Bearer\s+)[A-Za-z0-9._\-=/+]{12,}`)
	rxHash    = regexp.MustCompile(`(?i)((?:api_?hash|client_?secret)["'\s:=]+)([a-f0-9]{16,64})`)
	rxSession = regexp.MustCompile(`(?i)((?:session(?:_?(?:user|uploader|string|str))?|StringSession)["'\s:=]+)([A-Za-z0-9+/=_\-]{20,})`)
	rxBot     = regexp.MustCompile(`\b\d{7,12}:[A-Za-z0-9_-]{25,}\b`)
	rxPhone   = regexp.MustCompile(`\+(\d{2,3})(\d{4,9})(\d{2})\b`)
)

func RedactString(s string) string {
	out := rxBearer.ReplaceAllString(s, "${1}[REDACTED_BEARER]")
	out = rxHash.ReplaceAllString(out, "${1}[REDACTED_API_HASH]")
	out = rxSession.ReplaceAllString(out, "${1}[REDACTED_SESSION]")
	out = rxBot.ReplaceAllString(out, "[REDACTED_BOT_TOKEN]")
	return rxPhone.ReplaceAllString(out, "+${1}******${3}")
}

type Sink interface {
	Publish(ev DebugEvent)
}

type Hub struct {
	seq   atomic.Uint64
	mu    sync.RWMutex
	sinks []Sink
}

func NewHub() *Hub {
	return &Hub{}
}

func (h *Hub) AddSink(s Sink) {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.sinks = append(h.sinks, s)
}

func (h *Hub) Emit(ev DebugEvent) {
	ev.Seq = h.seq.Add(1)
	if ev.TsUTC == "" {
		ev.TsUTC = time.Now().UTC().Format(time.RFC3339Nano)
	}
	ev.Message = RedactString(ev.Message)
	for k, v := range ev.Context {
		if str, ok := v.(string); ok {
			ev.Context[k] = RedactString(str)
		}
	}

	h.mu.RLock()
	sinks := append([]Sink(nil), h.sinks...)
	h.mu.RUnlock()

	for _, s := range sinks {
		s.Publish(ev)
	}
}

func (h *Hub) Info(origin, msg string, ctx map[string]any) {
	h.Emit(DebugEvent{Level: "INFO", Origin: origin, Message: msg, Context: ctx})
}

func (h *Hub) Warn(origin, code, msg string, ctx map[string]any) {
	h.Emit(DebugEvent{Level: "WARN", Origin: origin, ErrorCode: code, Message: msg, Context: ctx})
}

func (h *Hub) Error(origin, code, msg string, ctx map[string]any) {
	h.Emit(DebugEvent{Level: "ERROR", Origin: origin, ErrorCode: code, Message: msg, Context: ctx})
}

// RecoverAndEmit captures panics in Go workers and reports a structured FATAL DebugEvent
// before letting callers fail safely without crashing unlogged.
func (h *Hub) RecoverAndEmit(origin, jobID string, r any) {
	if r == nil {
		return
	}
	stack := string(debug.Stack())
	h.Emit(DebugEvent{
		Level:     "FATAL",
		Origin:    origin,
		JobID:     jobID,
		ErrorCode: "GO_WORKER_PANIC",
		Message:   fmt.Sprintf("Panic capturado em %s: %v", origin, r),
		Context: map[string]any{
			"stack": RedactString(stack),
		},
	})
}
