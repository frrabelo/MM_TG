package tg

import (
	"context"
	"sync"

	"github.com/gotd/td/session"
)

// VaultSessionStorage stores MTProto session bytes safely in RAM and notifies a Vault callback
// whenever gotd writes an update, avoiding concurrent SQLite *.session file locks.
type VaultSessionStorage struct {
	mu      sync.RWMutex
	data    []byte
	onDirty func([]byte)
}

var _ session.Storage = (*VaultSessionStorage)(nil)

func NewVaultSessionStorage(initial []byte, onDirty func([]byte)) *VaultSessionStorage {
	cp := make([]byte, len(initial))
	copy(cp, initial)
	return &VaultSessionStorage{data: cp, onDirty: onDirty}
}

func (s *VaultSessionStorage) LoadSession(_ context.Context) ([]byte, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if len(s.data) == 0 {
		return nil, session.ErrNotFound
	}
	out := make([]byte, len(s.data))
	copy(out, s.data)
	return out, nil
}

func (s *VaultSessionStorage) StoreSession(_ context.Context, data []byte) error {
	s.mu.Lock()
	cp := make([]byte, len(data))
	copy(cp, data)
	s.data = cp
	cb := s.onDirty
	s.mu.Unlock()
	if cb != nil {
		cb(cp)
	}
	return nil
}

func (s *VaultSessionStorage) Snapshot() []byte {
	s.mu.RLock()
	defer s.mu.RUnlock()
	cp := make([]byte, len(s.data))
	copy(cp, s.data)
	return cp
}
