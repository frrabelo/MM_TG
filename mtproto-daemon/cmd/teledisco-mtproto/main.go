package main

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"flag"
	"fmt"
	"net"
	"os"
	"os/signal"
	"path/filepath"
	"sync"
	"syscall"

	"maumaugram/mtproto/internal/buildinfo"
	"maumaugram/mtproto/internal/clone"
	"maumaugram/mtproto/internal/ipc"
	"maumaugram/mtproto/internal/telemetry"
	"maumaugram/mtproto/internal/tg"
)

type ipcTelemetrySink struct {
	mu    sync.RWMutex
	conns map[*ipc.FramedConn]struct{}
}

func newIPCTelemetrySink() *ipcTelemetrySink {
	return &ipcTelemetrySink{conns: make(map[*ipc.FramedConn]struct{})}
}

func (s *ipcTelemetrySink) Add(c *ipc.FramedConn) {
	s.mu.Lock()
	s.conns[c] = struct{}{}
	s.mu.Unlock()
}

func (s *ipcTelemetrySink) Remove(c *ipc.FramedConn) {
	s.mu.Lock()
	delete(s.conns, c)
	s.mu.Unlock()
}

func (s *ipcTelemetrySink) Publish(ev telemetry.DebugEvent) {
	b, err := json.Marshal(ev)
	if err != nil {
		return
	}
	s.mu.RLock()
	targets := make([]*ipc.FramedConn, 0, len(s.conns))
	for c := range s.conns {
		targets = append(targets, c)
	}
	s.mu.RUnlock()

	for _, c := range targets {
		_ = c.WriteFrame(ipc.FrameTelemetry, b)
	}
}

func main() {
	endpoint := flag.String("endpoint", "", "Named Pipe (Windows) or Unix Socket path (Linux)")
	ipcToken := flag.String("token", "", "Required IPC handshake token")
	staging := flag.String("staging", filepath.Join(os.TempDir(), "maumaugram-staging"), "Staging dir for protected clone")
	flag.Parse()

	if *endpoint == "" {
		fmt.Fprintln(os.Stderr, "--endpoint obrigatorio")
		os.Exit(2)
	}

	hub := telemetry.NewHub()
	telSink := newIPCTelemetrySink()
	hub.AddSink(telSink)

	svc := tg.NewService(hub)
	cloner := clone.NewEngine(svc, hub)

	listener, err := ipc.ListenEndpoint(*endpoint)
	if err != nil {
		fmt.Fprintf(os.Stderr, "falha ao abrir IPC %s: %v\n", *endpoint, err)
		os.Exit(1)
	}
	defer listener.Close()

	hub.Info("go-mtproto", fmt.Sprintf("teledisco-mtproto v%s ouvindo em %s", buildinfo.Version, *endpoint), nil)

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	go func() {
		<-ctx.Done()
		svc.Stop()
		_ = listener.Close()
	}()

	for {
		conn, err := listener.Accept()
		if err != nil {
			if ctx.Err() != nil {
				return
			}
			continue
		}
		go handleClient(ctx, conn, *ipcToken, *staging, hub, telSink, svc, cloner)
	}
}

func handleClient(
	ctx context.Context,
	raw net.Conn,
	expectedToken string,
	stagingDir string,
	hub *telemetry.Hub,
	telSink *ipcTelemetrySink,
	svc *tg.Service,
	cloner *clone.Engine,
) {
	fc := ipc.NewFramedConn(raw)
	telSink.Add(fc)
	defer func() {
		telSink.Remove(fc)
		_ = fc.Close()
		if r := recover(); r != nil {
			hub.RecoverAndEmit("go-mtproto", "", r)
		}
	}()

	for {
		kind, data, err := fc.ReadFrame()
		if err != nil {
			return
		}
		if kind != ipc.FrameControlReq {
			continue
		}
		var req ipc.Request
		if err := json.Unmarshal(data, &req); err != nil {
			_ = fc.WriteJSON(ipc.FrameControlResp, ipc.Response{OK: false, Error: err.Error()})
			continue
		}
		if expectedToken != "" && req.Token != expectedToken {
			_ = fc.WriteJSON(ipc.FrameControlResp, ipc.Response{ID: req.ID, OK: false, Code: "IPC_UNAUTHORIZED", Error: "Token IPC invalido"})
			continue
		}

		resp := dispatchRPC(ctx, req, stagingDir, hub, svc, cloner, fc)
		_ = fc.WriteJSON(ipc.FrameControlResp, resp)
	}
}

func dispatchRPC(
	ctx context.Context,
	req ipc.Request,
	stagingDir string,
	hub *telemetry.Hub,
	svc *tg.Service,
	cloner *clone.Engine,
	fc *ipc.FramedConn,
) ipc.Response {
	switch req.Method {
	case "ping":
		return ipc.Response{ID: req.ID, OK: true, Payload: map[string]any{"version": buildinfo.Version, "commit": buildinfo.Commit}}

	case "connect":
		var p struct {
			APIID         int    `json:"api_id"`
			APIHash       string `json:"api_hash"`
			SessionBase64 string `json:"session_base64"`
		}
		if err := json.Unmarshal(req.Payload, &p); err != nil {
			return ipc.Response{ID: req.ID, OK: false, Error: err.Error()}
		}
		id, hash, ok := buildinfo.ResolveAPICredentials(p.APIID, p.APIHash)
		if !ok {
			return ipc.Response{ID: req.ID, OK: false, Code: "MTPROTO_API_INVALID", Error: "Credenciais API Telegram ausentes ou invalidas"}
		}
		sessBytes, _ := base64.StdEncoding.DecodeString(p.SessionBase64)
		err := svc.StartPrimary(ctx, id, hash, sessBytes, func(updated []byte) {
			hub.Emit(telemetry.DebugEvent{
				Level:   "DEBUG",
				Origin:  "go-mtproto",
				Message: "Sessao MTProto atualizada para cofre Vault",
				Context: map[string]any{"session_update_b64": base64.StdEncoding.EncodeToString(updated)},
			})
		})
		if err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		st, _ := svc.AuthStatus(ctx)
		return ipc.Response{ID: req.ID, OK: true, Payload: st}

	case "send_code":
		var p struct {
			Phone string `json:"phone"`
		}
		_ = json.Unmarshal(req.Payload, &p)
		viaApp, norm, err := svc.SendPhoneCode(ctx, p.Phone)
		if err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		return ipc.Response{ID: req.ID, OK: true, Payload: map[string]any{"via_app": viaApp, "phone": norm}}

	case "sign_in":
		var p struct {
			Code string `json:"code"`
		}
		_ = json.Unmarshal(req.Payload, &p)
		needPw, err := svc.SignInCode(ctx, p.Code)
		if err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		return ipc.Response{ID: req.ID, OK: true, Payload: map[string]any{"need_password": needPw}}

	case "check_2fa":
		var p struct {
			Password string `json:"password"`
		}
		_ = json.Unmarshal(req.Payload, &p)
		if err := svc.CheckPassword2FA(ctx, p.Password); err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		return ipc.Response{ID: req.ID, OK: true}

	case "start_qr":
		go func() {
			needPw, err := svc.StartQRLogin(ctx, func(url string, exp int64) {
				hub.Emit(telemetry.DebugEvent{
					Level:   "INFO",
					Origin:  "go-mtproto",
					Message: "QR Token atualizado",
					Context: map[string]any{"qr_url": url, "expires": exp},
				})
			})
			if err != nil {
				code, msg := tg.TranslateError(err)
				hub.Error("go-mtproto", code, msg, nil)
			} else if needPw {
				hub.Info("go-mtproto", "QR escaneado; aguardando senha 2FA", map[string]any{"need_password": true})
			}
		}()
		return ipc.Response{ID: req.ID, OK: true}

	case "list_dialogs":
		list, err := svc.ListDialogs(ctx, 500)
		if err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		return ipc.Response{ID: req.ID, OK: true, Payload: list}

	case "list_topics":
		var p struct {
			ChannelID  int64 `json:"channel_id"`
			AccessHash int64 `json:"access_hash"`
		}
		_ = json.Unmarshal(req.Payload, &p)
		topics, err := svc.ListForumTopics(ctx, p.ChannelID, p.AccessHash)
		if err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		return ipc.Response{ID: req.ID, OK: true, Payload: topics}

	case "ensure_main_channel":
		var p struct {
			ID   int64 `json:"id"`
			Hash int64 `json:"hash"`
		}
		_ = json.Unmarshal(req.Payload, &p)
		ch, err := svc.EnsureMainChannel(ctx, p.ID, p.Hash)
		if err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		return ipc.Response{ID: req.ID, OK: true, Payload: ch}

	case "start_clone":
		var p struct {
			Spec         clone.CloneJobSpec `json:"spec"`
			StartAfterID int64              `json:"start_after_id"`
		}
		if err := json.Unmarshal(req.Payload, &p); err != nil {
			return ipc.Response{ID: req.ID, OK: false, Error: err.Error()}
		}
		go func() {
			err := cloner.StartJob(ctx, p.Spec, p.StartAfterID, stagingDir, func(res clone.ItemResult) {
				hub.Emit(telemetry.DebugEvent{
					Level:     "INFO",
					Origin:    "go-cloner",
					JobID:     res.JobID,
					MsgID:     res.SourceMsgID,
					ErrorCode: res.ErrorCode,
					Message:   fmt.Sprintf("Item %d => %s (%s)", res.SourceMsgID, res.State, res.MediaKind),
					Context:   map[string]any{"item_result": res},
				})
			})
			if err != nil {
				hub.Error("go-cloner", "CLONE_JOB_STOPPED", err.Error(), map[string]any{"job_id": p.Spec.JobID})
			}
		}()
		return ipc.Response{ID: req.ID, OK: true}

	case "cancel_clone":
		var p struct {
			JobID string `json:"job_id"`
		}
		_ = json.Unmarshal(req.Payload, &p)
		ok := cloner.CancelJob(p.JobID)
		return ipc.Response{ID: req.ID, OK: true, Payload: map[string]any{"cancelled": ok}}

	case "read_range":
		var p struct {
			Peer  tg.PeerRef `json:"peer"`
			MsgID int        `json:"msg_id"`
			Start int64      `json:"start"`
			End   int64      `json:"end"`
		}
		_ = json.Unmarshal(req.Payload, &p)
		err := svc.ReadRange(ctx, p.Peer, p.MsgID, p.Start, p.End, func(chunk []byte) error {
			return fc.WriteFrame(ipc.FrameChunkData, chunk)
		})
		if err != nil {
			code, msg := tg.TranslateError(err)
			return ipc.Response{ID: req.ID, OK: false, Code: code, Error: msg}
		}
		return ipc.Response{ID: req.ID, OK: true}

	case "logout":
		_ = svc.Logout(ctx)
		return ipc.Response{ID: req.ID, OK: true}

	default:
		return ipc.Response{ID: req.ID, OK: false, Code: "IPC_UNKNOWN_METHOD", Error: "Metodo desconhecido: " + req.Method}
	}
}
