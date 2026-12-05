package tg

import (
	"context"
	"errors"
	"time"

	"github.com/gotd/td/telegram/auth"
	"github.com/gotd/td/telegram/auth/qrlogin"
	"github.com/gotd/td/tg"
)

type SelfInfo struct {
	Authorized bool   `json:"authorized"`
	ID         int64  `json:"id"`
	Name       string `json:"name"`
	Username   string `json:"username"`
	Phone      string `json:"phone"`
}

func (s *Service) AuthStatus(ctx context.Context) (SelfInfo, error) {
	c := s.Client()
	if c == nil {
		return SelfInfo{Authorized: false}, errors.New("cliente MTProto nao inicializado")
	}
	st, err := c.Auth().Status(ctx)
	if err != nil {
		return SelfInfo{Authorized: false}, err
	}
	if !st.Authorized {
		return SelfInfo{Authorized: false}, nil
	}
	self, err := c.Self(ctx)
	if err != nil {
		return SelfInfo{Authorized: false}, err
	}
	name := self.FirstName
	if self.LastName != "" {
		name += " " + self.LastName
	}
	return SelfInfo{
		Authorized: true,
		ID:         self.ID,
		Name:       name,
		Username:   self.Username,
		Phone:      self.Phone,
	}, nil
}

func (s *Service) SendPhoneCode(ctx context.Context, rawPhone string) (bool, string, error) {
	norm, err := NormalizePhone(rawPhone)
	if err != nil {
		return false, "", err
	}
	c := s.Client()
	if c == nil {
		return false, "", errors.New("cliente MTProto nao inicializado")
	}

	sent, err := c.Auth().SendCode(ctx, norm, auth.SendCodeOptions{})
	if err != nil {
		return false, "", err
	}
	var hash string
	var viaApp bool
	switch v := sent.(type) {
	case *tg.AuthSentCode:
		hash = v.PhoneCodeHash
		_, viaApp = v.Type.(*tg.AuthSentCodeTypeApp)
	default:
		return false, "", errors.New("tipo inesperado de AuthSentCode")
	}

	s.phoneHashMu.Lock()
	s.pendingHash = hash
	s.pendingTel = norm
	s.phoneHashMu.Unlock()

	return viaApp, norm, nil
}

func (s *Service) SignInCode(ctx context.Context, code string) (needPassword bool, err error) {
	c := s.Client()
	if c == nil {
		return false, errors.New("cliente MTProto nao inicializado")
	}
	s.phoneHashMu.Lock()
	phone := s.pendingTel
	hash := s.pendingHash
	s.phoneHashMu.Unlock()

	_, err = c.Auth().SignIn(ctx, phone, code, hash)
	if errors.Is(err, auth.ErrPasswordAuthNeeded) {
		return true, nil
	}
	return false, err
}

func (s *Service) CheckPassword2FA(ctx context.Context, password string) error {
	c := s.Client()
	if c == nil {
		return errors.New("cliente MTProto nao inicializado")
	}
	_, err := c.Auth().Password(ctx, password)
	return err
}

func (s *Service) StartQRLogin(ctx context.Context, onToken func(url string, expiresUnix int64)) (needPassword bool, err error) {
	c := s.Client()
	if c == nil {
		return false, errors.New("cliente MTProto nao inicializado")
	}
	_, err = c.QR().Auth(ctx, s.loggedIn, func(_ context.Context, token qrlogin.Token) error {
		if onToken != nil {
			onToken(token.URL(), token.Expires().Unix())
		}
		return nil
	})
	if errors.Is(err, auth.ErrPasswordAuthNeeded) {
		return true, nil
	}
	return false, err
}

func (s *Service) Logout(ctx context.Context) error {
	c := s.Client()
	if c == nil {
		return nil
	}
	lctx, cancel := context.WithTimeout(ctx, 10*time.Second)
	defer cancel()
	_, err := c.LogOut(lctx)
	s.Stop()
	return err
}
