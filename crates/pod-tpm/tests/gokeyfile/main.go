// A signer of a key file by go-tpm-keyfiles, for the test of pod-tpm
// against swtpm (tests/keyfile_tools.rs): it reads the key file with
// keyfile.Decode, loads it with keyfile.LoadKey under its parent, runs each
// statement of its policy as openssl_tpm2_engine runs it, and signs a
// SHA-256 digest with ECDSA. go-tpm-keyfiles runs no policy itself: its
// signer takes a password or an HMAC session alone. The body of
// TPM2_PolicyPCR in a key file is the selection, then the digest of the
// values (the layout that openssl_tpm2_engine writes); the command takes
// the digest as a TPM2B first.
//
//	gokeyfile SOCKET KEYFILE DIGEST_HEX
//
// It writes the signature as hex of R and S, 32 bytes each. A statement
// other than TPM2_PolicyPCR ends it with exit code 3 and its reason.
package main

import (
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"io"
	"net"
	"os"

	keyfile "github.com/foxboron/go-tpm-keyfiles"
	"github.com/google/go-tpm/tpm2"
	"github.com/google/go-tpm/tpm2/transport"
)

const ccPolicyPCR = 0x0000017F

// socket is the command channel of swtpm: a raw frame each way.
type socket struct{ conn net.Conn }

func (s socket) Send(command []byte) ([]byte, error) {
	if _, err := s.conn.Write(command); err != nil {
		return nil, err
	}
	head := make([]byte, 10)
	if _, err := io.ReadFull(s.conn, head); err != nil {
		return nil, err
	}
	size := binary.BigEndian.Uint32(head[2:6])
	if size < 10 || size > 4096 {
		return nil, fmt.Errorf("a response of %d bytes", size)
	}
	rest := make([]byte, size-10)
	if _, err := io.ReadFull(s.conn, rest); err != nil {
		return nil, err
	}
	return append(head, rest...), nil
}

func (s socket) Close() error { return s.conn.Close() }

var _ transport.TPMCloser = socket{}

// pcrBody is the body of the command TPM2_PolicyPCR from the body of the
// key file: the digest as a TPM2B, then the selection.
func pcrBody(body []byte) ([]byte, error) {
	if len(body) < 4 {
		return nil, fmt.Errorf("a body of TPM2_PolicyPCR of %d bytes", len(body))
	}
	at, count := 4, binary.BigEndian.Uint32(body)
	for i := uint32(0); i < count; i++ {
		if len(body) < at+3 || len(body) < at+3+int(body[at+2]) {
			return nil, fmt.Errorf("a selection of TPM2_PolicyPCR that is cut")
		}
		at += 3 + int(body[at+2])
	}
	digest := body[at:]
	out := binary.BigEndian.AppendUint16(nil, uint16(len(digest)))
	out = append(out, digest...)
	return append(out, body[:at]...), nil
}

// statement runs one statement of the policy on the policy session.
func statement(tpm transport.TPM, session tpm2.TPMISHPolicy, policy *keyfile.TPMPolicy) error {
	body, err := pcrBody(policy.CommandPolicy)
	if err != nil {
		return err
	}
	command := binary.BigEndian.AppendUint16(nil, uint16(tpm2.TPMSTNoSessions))
	command = binary.BigEndian.AppendUint32(command, uint32(14+len(body)))
	command = binary.BigEndian.AppendUint32(command, uint32(policy.CommandCode))
	command = binary.BigEndian.AppendUint32(command, uint32(session))
	command = append(command, body...)
	answer, err := tpm.Send(command)
	if err != nil {
		return err
	}
	if code := binary.BigEndian.Uint32(answer[6:10]); code != 0 {
		return fmt.Errorf("the statement 0x%x: response code 0x%x", policy.CommandCode, code)
	}
	return nil
}

func run() (int, error) {
	if len(os.Args) != 4 {
		return 64, fmt.Errorf("usage: gokeyfile SOCKET KEYFILE DIGEST_HEX")
	}
	digest, err := hex.DecodeString(os.Args[3])
	if err != nil || len(digest) != 32 {
		return 64, fmt.Errorf("the digest is not 32 bytes of hex")
	}
	text, err := os.ReadFile(os.Args[2])
	if err != nil {
		return 66, err
	}
	key, err := keyfile.Decode(text)
	if err != nil {
		return 65, fmt.Errorf("keyfile.Decode: %w", err)
	}
	for _, policy := range key.Policy {
		if policy.CommandCode != ccPolicyPCR {
			return 3, fmt.Errorf("the policy has the statement 0x%x: this program runs TPM2_PolicyPCR alone", policy.CommandCode)
		}
	}
	conn, err := net.Dial("unix", os.Args[1])
	if err != nil {
		return 69, err
	}
	tpm := socket{conn}
	defer tpm.Close()
	sess := keyfile.NewTPMSession(tpm)
	handle, parent, err := keyfile.LoadKey(sess, key, nil)
	if err != nil {
		return 1, fmt.Errorf("keyfile.LoadKey: %w", err)
	}
	defer keyfile.FlushHandle(tpm, parent)
	defer keyfile.FlushHandle(tpm, handle)
	run := func(tpm transport.TPM, session tpm2.TPMISHPolicy, _ tpm2.TPM2BNonce) error {
		for _, policy := range key.Policy {
			if err := statement(tpm, session, policy); err != nil {
				return err
			}
		}
		return nil
	}
	signed, err := tpm2.Sign{
		KeyHandle: tpm2.AuthHandle{Handle: handle.Handle, Name: handle.Name, Auth: tpm2.Policy(tpm2.TPMAlgSHA256, 16, run)},
		Digest:    tpm2.TPM2BDigest{Buffer: digest},
		InScheme: tpm2.TPMTSigScheme{
			Scheme:  tpm2.TPMAlgECDSA,
			Details: tpm2.NewTPMUSigScheme(tpm2.TPMAlgECDSA, &tpm2.TPMSSchemeHash{HashAlg: tpm2.TPMAlgSHA256}),
		},
		Validation: tpm2.TPMTTKHashCheck{Tag: tpm2.TPMSTHashCheck, Hierarchy: tpm2.TPMRHNull},
	}.Execute(tpm)
	if err != nil {
		return 1, fmt.Errorf("TPM2_Sign: %w", err)
	}
	ecc, err := signed.Signature.Signature.ECDSA()
	if err != nil {
		return 1, err
	}
	out := make([]byte, 64)
	copy(out[32-len(ecc.SignatureR.Buffer):32], ecc.SignatureR.Buffer)
	copy(out[64-len(ecc.SignatureS.Buffer):], ecc.SignatureS.Buffer)
	fmt.Println(hex.EncodeToString(out))
	return 0, nil
}

func main() {
	code, err := run()
	if err != nil {
		fmt.Fprintln(os.Stderr, "gokeyfile:", err)
	}
	os.Exit(code)
}
