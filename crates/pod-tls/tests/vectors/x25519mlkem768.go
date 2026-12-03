// The vectors of X25519MLKEM768 in src/crypto/hybrid_tests.rs, made by Go's
// crypto/mlkem and crypto/ecdh (Go 1.24 or later), a stack that pod-tls did
// not write. Run: go run x25519mlkem768.go [SERVER_SHARE_HEX]
//
// With no argument, it gives the client share of the seed 00..3f and the
// X25519 key 40..5f. With the server share of pod-tls, it gives the secret
// that the client side of Go takes from it.
package main

import (
	"crypto/ecdh"
	"crypto/mlkem"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"os"
)

func run(n, from int) []byte {
	b := make([]byte, n)
	for i := range b {
		b[i] = byte(from + i)
	}
	return b
}

func main() {
	kem, err := mlkem.NewDecapsulationKey768(run(64, 0))
	if err != nil {
		panic(err)
	}
	x, err := ecdh.X25519().NewPrivateKey(run(32, 0x40))
	if err != nil {
		panic(err)
	}
	share := append(kem.EncapsulationKey().Bytes(), x.PublicKey().Bytes()...)
	fmt.Printf("client share sha256 %x (%d bytes)\n", sha256.Sum256(share), len(share))
	if len(os.Args) < 2 {
		return
	}
	server, err := hex.DecodeString(os.Args[1])
	if err != nil || len(server) != 1088+32 {
		panic("the server share is 1120 bytes of hex")
	}
	kemSecret, err := kem.Decapsulate(server[:1088])
	if err != nil {
		panic(err)
	}
	peer, err := ecdh.X25519().NewPublicKey(server[1088:])
	if err != nil {
		panic(err)
	}
	xSecret, err := x.ECDH(peer)
	if err != nil {
		panic(err)
	}
	fmt.Printf("server share sha256 %x\n", sha256.Sum256(server))
	fmt.Printf("secret %x\n", append(kemSecret, xSecret...))
}
