package tg

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"fmt"
	"strings"
	"sync"
	"time"

	"github.com/gotd/td/telegram"
	"github.com/gotd/td/telegram/auth/qrlogin"
	"github.com/gotd/td/tg"
	"github.com/gotd/td/tgerr"

	"maumaugram/mtproto/internal/telemetry"
)

type PeerRef struct {
	Type       string `json:"type"` // self | channel | group
	ID         int64  `json:"id"`
	AccessHash int64  `json:"access_hash"`
}

func (p PeerRef) ToInputPeer() tg.InputPeerClass {
	switch p.Type {
	case "self", "":
		return &tg.InputPeerSelf{}
	case "channel", "forum", "supergroup":
		return &tg.InputPeerChannel{ChannelID: p.ID, AccessHash: p.AccessHash}
	case "group":
		return &tg.InputPeerChat{ChatID: p.ID}
	default:
		return &tg.InputPeerChannel{ChannelID: p.ID, AccessHash: p.AccessHash}
	}
}

type Service struct {
	mu         sync.RWMutex
	appID      int
	appHash    string
	client     *telegram.Client
	dispatcher tg.UpdateDispatcher
	loggedIn   qrlogin.LoggedIn
	storage    *VaultSessionStorage
	botStorage *VaultSessionStorage
	botClient  *telegram.Client
	hub        *telemetry.Hub

	runCancel context.CancelFunc
	readyCh   chan struct{}
	runErr    error

	phoneHashMu sync.Mutex
	pendingHash string
	pendingTel  string

	msgCacheMu sync.RWMutex
	msgCache   map[string]cachedMessage
}

type cachedMessage struct {
	msg       *tg.Message
	expiresAt time.Time
}

func NewService(hub *telemetry.Hub) *Service {
	return &Service{
		hub:      hub,
		msgCache: make(map[string]cachedMessage),
	}
}

// StartPrimary connects the single primary MTProto client (eliminating concurrent SQLite session locks).
func (s *Service) StartPrimary(ctx context.Context, appID int, appHash string, sessionBytes []byte, onDirty func([]byte)) error {
	s.mu.Lock()
	if s.runCancel != nil {
		s.runCancel()
	}
	s.appID = appID
	s.appHash = appHash
	s.storage = NewVaultSessionStorage(sessionBytes, onDirty)
	s.dispatcher = tg.NewUpdateDispatcher()
	s.loggedIn = qrlogin.OnLoginToken(s.dispatcher)
	s.readyCh = make(chan struct{})
	s.runErr = nil

	c := telegram.NewClient(appID, appHash, telegram.Options{
		SessionStorage: s.storage,
		UpdateHandler:  s.dispatcher,
		AllowCDN:       true,
		Device: telegram.DeviceConfig{
			DeviceModel:   "MauMauGram TeleDisco",
			AppVersion:    "1.0.0",
			SystemVersion: "Desktop",
		},
		OnAuthLost: func(_ context.Context, err error) error {
			s.hub.Error("go-mtproto", "MTPROTO_SESSION_REVOKED", "Sessao revogada no Telegram", map[string]any{"err": err.Error()})
			return nil
		},
	})
	s.client = c

	runCtx, cancel := context.WithCancel(context.Background())
	s.runCancel = cancel
	ready := s.readyCh
	s.mu.Unlock()

	go func() {
		defer func() {
			if r := recover(); r != nil {
				s.hub.RecoverAndEmit("go-mtproto", "", r)
			}
		}()
		err := c.Run(runCtx, func(rctx context.Context) error {
			close(ready)
			<-rctx.Done()
			return rctx.Err()
		})
		s.mu.Lock()
		s.runErr = err
		s.mu.Unlock()
	}()

	select {
	case <-ready:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	case <-time.After(30 * time.Second):
		return errors.New("timeout iniciando cliente MTProto")
	}
}

func (s *Service) Client() *telegram.Client {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return s.client
}

func (s *Service) API() *tg.Client {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if s.client == nil {
		return nil
	}
	return s.client.API()
}

func (s *Service) Stop() {
	s.mu.Lock()
	cancel := s.runCancel
	s.runCancel = nil
	s.mu.Unlock()
	if cancel != nil {
		cancel()
	}
}

func (s *Service) RandInt64() int64 {
	var b [8]byte
	_, _ = rand.Read(b[:])
	v := int64(binary.LittleEndian.Uint64(b[:]))
	if v == 0 {
		return time.Now().UnixNano()
	}
	return v
}

// TranslateError maps MTProto RPC errors to canonical user-facing PT-BR messages and typed ErrorCode.
func TranslateError(err error) (code string, msg string) {
	if err == nil {
		return "", ""
	}
	if d, ok := tgerr.AsFloodWait(err); ok {
		return "MTPROTO_FLOOD_WAIT", fmt.Sprintf("Muitas tentativas. Aguarde %d segundos.", int(d.Seconds())+1)
	}
	raw := err.Error()
	var rpc *tgerr.Error
	if errors.As(err, &rpc) {
		raw = rpc.Message
	}

	checks := []struct {
		key  string
		code string
		msg  string
	}{
		{"PHONE_NUMBER_INVALID", "MTPROTO_PHONE_INVALID", "Número de telefone inválido. Digite com DDD, ex.: +55 00 00000-0000"},
		{"PHONE_CODE_INVALID", "MTPROTO_CODE_INVALID", "Código incorreto."},
		{"PHONE_CODE_EXPIRED", "MTPROTO_CODE_EXPIRED", "Código expirou. Peça outro."},
		{"PASSWORD_HASH_INVALID", "MTPROTO_2FA_INVALID", "Senha de verificação em duas etapas incorreta."},
		{"API_ID_INVALID", "MTPROTO_API_INVALID", "Credencial API ID/Hash inválida."},
		{"PHONE_NUMBER_BANNED", "MTPROTO_PHONE_BANNED", "Esse número está banido pelo Telegram."},
		{"CHAT_ADMIN_REQUIRED", "MTPROTO_CHAT_ADMIN_REQUIRED", "Sem permissão de escrita/administrador no canal destino (CHAT_ADMIN_REQUIRED)."},
		{"CHAT_WRITE_FORBIDDEN", "MTPROTO_CHAT_WRITE_FORBIDDEN", "Envio bloqueado neste canal/grupo."},
		{"CHAT_FORWARDS_RESTRICTED", "MTPROTO_FORWARDS_RESTRICTED", "Canal protegido contra encaminhamento direto."},
		{"FILE_REFERENCE", "MTPROTO_FILE_REF_EXPIRED", "Referência de mídia expirada."},
		{"AUTH_KEY_UNREGISTERED", "MTPROTO_SESSION_REVOKED", "Sessão inválida ou expirada."},
		{"SESSION_REVOKED", "MTPROTO_SESSION_REVOKED", "Sessão revogada pelo usuário."},
	}
	for _, c := range checks {
		if strings.Contains(raw, c.key) {
			return c.code, c.msg
		}
	}
	return "MTPROTO_RPC_ERROR", raw
}
